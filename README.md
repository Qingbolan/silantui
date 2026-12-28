<h1 align="center">
  <img src="assets/readme/silantui.svg" alt="SilanTUI" width="360">
</h1>

<p align="center">
  <strong>Live progress and readable logs for Python, Rust, C and C++.</strong><br>
  Track a run, stream model replies and share one MCP tool with Claude Code and Codex.
</p>

<p align="center">
  <a href="https://github.com/Qingbolan/silantui/actions/workflows/platforms.yml"><img alt="Platform tests" src="https://github.com/Qingbolan/silantui/actions/workflows/platforms.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/Qingbolan/silantui/releases"><img alt="GitHub release" src="https://img.shields.io/github/v/release/Qingbolan/silantui?color=328c78&amp;label=release"></a>
  <a href="https://pypi.org/project/silantui/"><img alt="PyPI version" src="https://img.shields.io/pypi/v/silantui?color=447cc4"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-59667c"></a>
</p>

<p align="center">
  <a href="#quickstart">Quickstart</a> ·
  <a href="#model-commands">Models</a> ·
  <a href="#mcp-for-claude-code-and-codex">MCP</a> ·
  <a href="#interactive-questions">Questions</a> ·
  <a href="#numbered-headings">Headings</a> ·
  <a href="#live-experiments">Live experiments</a> ·
  <a href="#parallel-jobs">Parallel jobs</a> ·
  <a href="#native-sdk">C &amp; C++</a> ·
  <a href="#rust">Rust</a> ·
  <a href="#interactive-cli">CLI</a> ·
  <a href="#coding-agents">Coding agents</a> ·
  <a href="docs/LOGGER.md">Logger reference</a>
</p>

![The SilanTUI example MCP client discovers the ask tool and streams a dataset review into a live terminal panel](assets/readme/mcp.gif)

<p align="center">
  <sub>New in 1.6 · Python MCP client calling the Rust server with a local example response</sub><br>
  <a href="#model-commands">Configure a model</a> ·
  <a href="#mcp-for-claude-code-and-codex">Connect your assistant</a> ·
  <a href="examples/mcp_client.py">View the client</a>
</p>

- **Python** — Import a subclassable `ModernLogger`. PyO3 connects it to the Rust renderer. Wheels have zero Python runtime dependencies.
- **C and C++** — Link a prebuilt native SDK with CMake. Share group counters, transcripts and checkpoints with Python.
- **Rust** — Write to a terminal or any `std::io::Write` sink. Compose tables, menus, forms and dashboards with Ratatui.
- **CI** — Redirect stdout to get one final progress summary. Temporary progress disappears. Keep a transcript and checkpoint when a run spans processes.

## Quickstart

### Python

Install [SilanTUI on PyPI](https://pypi.org/project/silantui/1.6.0/) in your project environment. Wheels for CPython 3.8+ cover Linux and macOS (x86-64 and Arm64) and Windows (x86-64). The wheels include the Rust renderer.

```sh
python -m pip install silantui==1.6.0
```

For C11 or C++17, [download the native SDK](#native-sdk). Rust projects can [use the tagged crate](#rust).

<details>
<summary>GitHub Releases, offline installs and source builds</summary>

Pip can also select a wheel directly from the GitHub release.

```sh
python -m pip install --no-index --find-links https://github.com/Qingbolan/silantui/releases/expanded_assets/v1.6.0 silantui==1.6.0
```

Download a compatible wheel from [Releases](https://github.com/Qingbolan/silantui/releases) or use the GitHub CLI to let pip select it locally.

```sh
gh release download v1.6.0 -R Qingbolan/silantui -p '*.whl' -D wheels
python -m pip install --no-index --find-links wheels silantui==1.6.0
```

With Git and stable Rust installed, build the tagged source directly.

```sh
python -m pip install "silantui @ git+https://github.com/Qingbolan/silantui.git@v1.6.0"
```

</details>

### Your first job

```python
from silantui import ModernLogger

log = ModernLogger("dataset", persist=False)
log.section("Validation")
rows = ["Paris", "", "Singapore"]

with log.action("Read records", next_step="Report results"):
    with log.progress_bar(len(rows), "Records") as (progress, task):
        for number, row in enumerate(rows, start=1):
            if not row.strip():
                log.warning("Empty record at row %d", number)
            progress.advance(task)

with log.action("Report results"):
    log.metrics({"Checked": len(rows), "Empty": rows.count("")})
```

A **section** groups related work and restarts numbering at 01. An **action** owns a step while its block runs. A **progress bar** counts items within that step. Use `stage()` to announce a phase and `info()` for events. Neither changes the counter.

| Marker | Meaning |
| --- | --- |
| `✓ 01` | The block returned normally. Check the metrics for data quality. |
| `❯ 02` | Work is running. The bar or experiment below it updates in place. |
| `○ 03` | A preview of the next action, shown when space permits. |
| `× 02` | The block raised an exception or was interrupted. The exception propagates. |

Use `log.step("Read records")` for a one-time marker. Use `with log.action(...)` for live status. Both share one counter. Redirected jobs keep plain numbered headings and omit previews.

Try the [complete Python example](examples/benchmark.py) or [subclass the logger](examples/ci_check.py) to give a build its own reporting methods. The [GEM-Bench contract test](tests/test_bindings.py) covers all 19 original logger methods.

## Model commands

Run one prompt in a shell, load the same instruction in Python, or expose it as an MCP tool. SilanTUI 1.6 supports OpenAI-compatible chat completions and Anthropic Messages. Logging works offline. A model request happens only when you call it.

### Configure a connection

Choose your service's model ID in place of `fast`. For an OpenAI-compatible endpoint, set `LAB_TOKEN` in your environment or secret manager, then save the variable name.

```sh
silantui configure --base-url https://models.example.org/v1 --token-env LAB_TOKEN --model fast
```

Already have a trusted project file containing `LAB_BASE_URL` and `LAB_API_KEY`? Use this alternative. The CLI records the file path and endpoint and reads the key on each new load. It never copies the key into the saved connection.

```sh
silantui configure --env-file ./project/.env --env-prefix LAB --model fast
```

Defaults live in `~/.silantui`. Set `SILANTUI_HOME` before configuring to keep a project separate. See [provider settings, credential selection and key rotation](docs/MODELS.md#set-up-one-endpoint).

### Ask once or save a command

```sh
silantui ask --no-stream "Class shares for 96 A and 32 B samples?"
silantui command review --system "Explain the imbalance and suggest a next step."
silantui run review --stream "96 samples in A, 32 in B."
```

![A complete reply shows class proportions, then the review command streams a recommendation](assets/readme/models.gif)

*Recorded with the SilanTUI CLI and a local service returning fixed example replies.*

| Input and output | Default | Choose explicitly |
| --- | --- | --- |
| Terminal stdout | Stream text as it arrives | `--no-stream` waits for the full reply |
| Redirected stdout | Write a complete answer | `--stream` flushes each fragment |
| Piped input | Read stdin to EOF | `silantui run review < results.txt` |

`ask` and `run` keep stdout for the answer and stderr for errors. They create no chat history. Check the exit status before using a streamed result.

### Call the same command in Python

```python
from silantui import LLM

review = LLM.load("review")
answer = review("96 samples in A, 32 in B.")
second = review.submit("60 samples in A, 40 in B.", model="careful")

for text in review.stream("Both classes have 64 samples."):
    print(text, end="", flush=True)
```

`LLM.load()` uses your defaults. Calling the object or its `submit` method returns a string. A model override lasts for one request. Use `pool.submit(review, text)` for a Future. [Concurrent workers](docs/MODELS.md#load-once-and-call-from-workers) · [Rust, C and C++ examples](docs/MODELS.md#rust-c-and-c)

## MCP for Claude Code and Codex

Give an assistant a second model to consult while keeping its primary model. The local stdio server exposes one tool, `ask`. Only approve prompts you want sent to the configured provider. Calls may incur charges.

**Choose one host** after configuring the connection. The installer uses the host CLI on your PATH. Run the Claude Code command from the project where you want the tool.

| Host | Register | Check | Remove |
| --- | --- | --- | --- |
| Claude Code (local project) | `silantui mcp install claude` | `claude mcp get silantui` | `claude mcp remove silantui -s local` |
| Codex | `silantui mcp install codex` | `codex mcp get silantui` | `codex mcp remove silantui` |

Restart the host if needed. Try this prompt in your assistant.

> Use the silantui server's ask tool to review this summary. Send only the summary. Class A has 96 samples. Class B has 32 samples.

For a dedicated reviewer, use `silantui mcp install codex --name reviewer --profile review`. To connect another MCP client, launch `silantui mcp --profile review` as its stdio subprocess.

Clients that supply a progress token can display reply fragments. The final tool result contains the full answer. [Run the Python MCP client](examples/mcp_client.py) with the optional `mcp` 2.x SDK or read the [protocol and setup guide](docs/MODELS.md#add-a-model-tool-to-claude-code-or-codex).


## Interactive questions

![An evaluation asks for a run name, a data split, two checks and confirmation, then reports the findings](assets/readme/questions.gif)

<p align="center">
  <sub>Interactive questions inside a live step · Rust renderer</sub><br>
  <a href="examples/questions.py">Run the demo</a> ·
  <a href="assets/readme/questions.png">Inspect a frame</a> ·
  <a href="#model-commands">Models</a> ·
  <a href="#mcp-for-claude-code-and-codex">MCP</a> ·
  <a href="#interactive-questions">Keyboard controls</a>
</p>

Pause before an expensive run, choose the data to process and confirm the plan. Each call waits for one answer. Other workers can keep running. When the dialog closes, the latest progress or experiment view returns with its keyboard controls.

```python
from silantui import ModernLogger

log = ModernLogger("evaluation", persist=False)
with log.action("Review inputs"):
    name = log.ask("Run name", default="baseline")
    split = log.select("Split", ["Validation", "Holdout"], default="Validation")
    checks = log.multiselect(
        "Which checks should run?",
        ["Missing values", "Duplicate rows", "Long labels"],
        default=["Missing values"], min_selected=1, max_selected=2,
    )
    start = log.confirm("Start evaluation?", default=False,
                        hint=f"{name}  /  {split}  /  {len(checks)} checks")
if start:
    log.step("Run checks")
```

| Question | Keyboard | Python returns |
| --- | --- | --- |
| `ask` | Edit a line, then press Enter | Text |
| `select` | ↑ ↓ to move, Enter to select | One label |
| `multiselect` | Space to toggle, Enter to submit | Labels in display order |
| `confirm` | Y or N, or use arrows and Enter | A boolean |

**In CI**, redirected input or output uses the explicit default immediately. Without one, Python raises `EOFError`. Esc or Ctrl+C raises `KeyboardInterrupt`. Answers are visible on screen and stay out of saved transcripts and checkpoints.

Dialogs, tables and progress bars share the same outer edges as the terminal resizes. A moving highlight marks the active question or experiment. Set `SILANTUI_MOTION=off` to stop the highlight.

[Python reference](docs/LOGGER.md#interactive-questions) · [C and C++](docs/NATIVE.md#interactive-questions) · [Rust questions](src/ui/logger/prompt.rs)

## Numbered headings

Start a chapter when the job enters a new phase. Use sections for subjects and subsections for related actions. SilanTUI 1.4 numbers all three levels as you go.

```python
from silantui import ModernLogger

log = ModernLogger("validation", persist=False)
log.chapter("Release validation")   # 1
log.section("Source tables")        # 1.1
log.subsection("Record matching")   # 1.1.1
with log.action("Compare records"):
    log.metrics({"Checked": 300, "Missing": 14})

log.subsection("Key repair")        # 1.1.2
log.step("Resolve missing keys")    # 01
assert log.heading_number == "1.1.2"
```

In Ghostty and Kitty, a rounded chapter tab slopes into a thin rule. Its outer edge lines up with the section numbers, step markers and progress bars. A section uses a bold title and a rule. A subsection uses a muted number. The title text stays selectable.

Each heading restarts steps at **01**. Jobs that only call `section()` keep their unnumbered tabs. [Resume a run](docs/LOGGER.md#numbered-headings) to recover its heading path and current step.

## Live experiments

![A rounded chapter tab above numbered sections, a running comparison and six expandable tables](assets/readme/actions.gif)

<p align="center">
  <sub>Release validation · 300 sample records · 6 tables · 3 rounds · Kitty graphics</sub><br>
  <a href="examples/live_steps.py">Run the demo</a> ·
  <a href="assets/readme/actions-expanded.png">Inspect a frame</a> ·
  <a href="#model-commands">Models</a> ·
  <a href="#mcp-for-claude-code-and-codex">MCP</a> ·
  <a href="#interactive-questions">Questions</a> ·
  <a href="#numbered-headings">Chapter styling</a> ·
  <a href="docs/LOGGER.md#live-steps">Step lifecycle</a>
</p>

After the second round, 14 records are missing. Expand the table to see where they went. Five invoices and nine payments still need a key. The last round resolves all 14 while the completed load step stays visible.

At round two, 132 of 174 cells match the published values. Which 42 still need attention? The table keeps the previous rounds in sight while the detail view shows the first five exceptions.

![Precedent comparing three rounds, with a gain of 132 correct cells and five of 42 remaining differences visible](assets/readme/experiment.png)

<details>
<summary>See the expanded view from round zero · rows 20–38 of 174</summary>

![Second page of residuals in a live Precedent run, with status, entity, ID, operation and variable](assets/readme/experiment-details.png)

</details>

These frames come from a running Precedent evaluation. Press **d** or **Space** to expand or collapse the current sample and **p** / **n** to turn pages. The saved transcript includes every submitted row.

```python
from silantui import ModernLogger

log = ModernLogger("evaluation", log_file="evaluation.log")
with log.experiment("Validation", interactive=True) as view:
    view.metrics({"Stage": "Comparing records", "Charts": 10})
    view.round("R0", 0, 3, {"Missing": 3})
    view.round("R1", 1, 3, {"Missing": 2})
    view.details("Residuals", ["Status", "Entity", "ID"],
                 [("Diff", "Luxembourg", "p100"), ("Miss", "Myanmar", "p115")],
                 preview=1)
```

In a real loop, open the view before the first slow operation. Call `metrics` when the stage changes and submit each round as it completes. The timer keeps ticking while a database query runs. Redirected output gets one final summary. Leave `interactive` off when your program reads stdin.

See the [Python guide](docs/LOGGER.md#live-experiments) and [C11 and C++17 examples](docs/NATIVE.md#live-experiments) for the shared Rust renderer.

## Parallel jobs

![Four GEM-Bench workers processing 400 responses while warnings and completion events appear below the progress bars](assets/readme/live.gif)

<p align="center">
  <sub>GEM-Bench · 400 saved responses · 4 workers · accelerated terminal replay</sub><br>
  <a href="assets/readme/progress.png">Still image</a> ·
  <a href="assets/gembench.mp4">Full recording</a> ·
  <a href="assets/gembench.log">Plain log</a> ·
  <a href="examples/gembench_replay.py">Source</a>
</p>

SilanTUI keeps live counters and worker messages together. In this run, one response was too short to score. The warning stays visible while the other workers finish. The final table accounts for all 399 eligible responses.

Use one group per worker, model or dataset. Your scheduler owns the work. Send one event per completed item to the group and the overall counter.

```python
from silantui import ModernLogger
from silantui.logging import ProgressGroups

log = ModernLogger("evaluation", persist=False)
groups = ProgressGroups("Encoding", [("Train", 2), ("Test", 1)], metric="Tokens")
progress, task = log.progress(3, groups)

with progress:
    for split, tokens in [("Train", 24), ("Test", 11), ("Train", 18)]:
        groups.advance(split, tokens)
        progress.advance(task)
```

The **Test** row finishes first, after one item and 11 tokens. The **Train** row finishes with two items and 42 tokens. The total reaches 3/3. Narrow terminals collapse the breakdown into a single progress line.

![GEM-Bench results showing 798 scores for 399 eligible responses, including the skipped GI-R item](assets/readme/scores.png)

<details>
<summary>Terminal graphics, resizing and output costs</summary>

Python live progress refreshes at 10 Hz with an immediate final frame. The active region adapts to terminal size changes. Terminals with Kitty graphics support draw the top-level tab in one row. Other color terminals use a compact band. Set `SILANTUI_GRAPHICS=off` to disable graphics.

Run `python examples/bench_logger.py` to measure 10,000 updates across four groups, including the number of writes and bytes sent to an in-memory sink.

</details>

## Logs and recovery

By default, `ModernLogger()` saves a UTF-8 log under `~/.silantui/logs/`. Set `SILANTUI_HOME` to move the directory or pass `log_file="run.log"` to choose a file. Keep the adjacent `.state.json` with it.

```python
from silantui import ModernLogger

log = ModernLogger(log_file="run.log")
log.section("Indexing")
with log.progress_bar(10, "Files") as (progress, task):
    progress.advance(task, 7)

# In a later process
restored = ModernLogger.resume("run.log")
pending = restored.resume_progress()
if pending is not None:
    progress, task = pending
    print(restored.current_section, progress.tasks[task].completed)  # Indexing 7
```

The checkpoint restores counters and elapsed time. Save completed item IDs and results separately so your scheduler can decide which work remains. [Read the recovery guide](docs/LOGGER.md#save-and-resume-a-run).

For disposable CI jobs use `persist=False`. An error message leaves the process exit status unchanged. The [CI example](examples/ci_check.py) validates JSON files and exits with status 1 on failure.

## Native SDK

Use the same Rust renderer from C11 or C++17. The SDK includes both headers, a shared library, a static library and a relocatable CMake package. Applications using the SDK run without Python or a Rust toolchain.

| Download 1.6.0 | x86-64 | Arm64 |
| --- | --- | --- |
| Linux (glibc) | [SDK](https://github.com/Qingbolan/silantui/releases/download/v1.6.0/silantui-native-1.6.0-linux-x86_64.zip) | [SDK](https://github.com/Qingbolan/silantui/releases/download/v1.6.0/silantui-native-1.6.0-linux-arm64.zip) |
| macOS | [SDK](https://github.com/Qingbolan/silantui/releases/download/v1.6.0/silantui-native-1.6.0-macos-x86_64.zip) | [SDK](https://github.com/Qingbolan/silantui/releases/download/v1.6.0/silantui-native-1.6.0-macos-arm64.zip) |
| Windows (MSVC) | [SDK](https://github.com/Qingbolan/silantui/releases/download/v1.6.0/silantui-native-1.6.0-windows-x86_64.zip) | — |

The Linux shared libraries require glibc 2.39 or newer. On older distributions, [build the SDK locally](docs/NATIVE.md#build-and-verify-locally). Python wheels use their own manylinux compatibility tags.

Extract the ZIP into `sdk/` beside your `CMakeLists.txt`. This example links the static library so you can run the executable on its own.

```cmake
cmake_minimum_required(VERSION 3.18)
project(batch LANGUAGES CXX)
find_package(SilanTUI 1.6 CONFIG REQUIRED)
add_executable(batch main.cpp)
target_compile_features(batch PRIVATE cxx_std_17)
target_link_libraries(batch PRIVATE SilanTUI::static)
```

### C++17

Save this as `main.cpp`. A progress object starts on construction and stops at the end of its scope. A worker can log a warning while the bars are active.

```cpp
#include <silantui/silantui.hpp>

int main() {
    silantui::ModernLogger log("evaluation");
    log.section("Evaluation pipeline");
    silantui::ProgressGroups groups("Encode", {{"A", 2}, {"B", 1}}, "items", "Tokens");
    log.action("Encode responses", [&] {
        auto progress = log.progress(3, groups);
        for (auto worker : {"A", "B", "A"}) {
            groups.advance(worker, 12);
            progress.advance();
        }
    });
    log.success("Evaluation complete");
}
```

```sh
cmake -S . -B build -DCMAKE_PREFIX_PATH="$PWD/sdk"
cmake --build build --config Release
```

Run `./build/batch` or `.\\build\\Release\\batch.exe` with Visual Studio. For dynamic linking use `SilanTUI::silantui` and deploy the shared library with the app. On Windows place `sdk/bin/silantui_native.dll` beside the executable.

### C11

Use `LANGUAGES C`, `main.c` and `c_std_11` in the same CMake project. The task handle identifies the counter, so each update takes just the handle and the increment.

```c
#include <silantui/silantui.h>
#include <stdio.h>

int main(void) {
    silantui_logger *log = silantui_logger_new(NULL);
    silantui_task *task = NULL;
    int result = 1;
    int started = 0;
    if (!log || silantui_section(log, "Evaluation pipeline") ||
        silantui_begin_step(log, "Encode responses", NULL)) goto done;
    started = 1;
    task = silantui_progress(log, 3, "Encode");
    if (!task || silantui_progress_start(task)) goto done;
    for (int i = 0; i < 3; ++i)
        if (silantui_advance(task, 1)) goto done;
    if (silantui_progress_stop(task)) goto done;
    result = 0;
done:
    if (result) fprintf(stderr, "%s\n", silantui_last_error());
    silantui_progress_free(task);
    if (started && silantui_end_step(log, result == 0)) result = 1;
    silantui_logger_free(log);
    return result;
}
```

See the [API mapping and recovery guide](docs/NATIVE.md), [C header](native/include/silantui/silantui.h) and [C++ header](native/include/silantui/silantui.hpp). The [consumer tests](native/tests) compare both link modes with an installed Python wheel, including logs saved on disk.

## Rust

Add the tagged crate with `cargo add silantui --git https://github.com/Qingbolan/silantui.git --tag v1.6.0`. The standalone binary runs without Python.

```rust
use silantui::{Level, ModernLogger};

fn main() -> std::io::Result<()> {
    let mut log = ModernLogger::terminal(Level::Info);
    log.section("Retrieval")?;
    log.step("Score three queries")?;
    {
        let mut progress = log.progress(3, "Scoring");
        for _ in 0..3 {
            progress.advance(1)?;
        }
    }
    log.success("Finished")
}
```

[Native logger](examples/benchmark.rs) · [Live dashboard](examples/dashboard.rs) · [Ratatui chat view](src/ui/chat.rs) · [Library tests](tests/core.rs)

## Interactive CLI

Run `silantui --demo` to explore the local chat UI without an API key. Type `/` to filter commands, use the arrow keys to select one and press Tab to complete it.

![Local SilanTUI demo with the slash-command menu open beneath the welcome screen](assets/readme/commands.png)

Use `/theme` to switch palettes, `/list` to browse sessions and `/export` to save Markdown. Press Esc to stop a streaming reply. See the [CLI guide](QUICKSTART.md) for providers, aliases and keyboard shortcuts.

## Coding agents

Start with [agent.md](agent.md) for public APIs and [the SilanTUI skill](SKU/silantui/SKILL.md) for runnable integration patterns. Agents editing this repository should also read [AGENTS.md](AGENTS.md).

> Add SilanTUI to the existing batch command. Keep the scheduler and exit codes. Show one progress group per worker, send logs to stderr when stdout carries JSON, and test both a successful and a failing run with piped output.

| I want to… | Start here |
| --- | --- |
| Connect a model or an MCP client | [Model commands](docs/MODELS.md) and [MCP client example](examples/mcp_client.py) |
| Replace a GEM-Bench import | [Python example](examples/benchmark.py) and [logger contract](tests/test_bindings.py) |
| Report a CI failure | [CheckLogger](examples/ci_check.py) and [downstream test](tests/test_ci_consumer.py) |
| Add C or C++ logging | [SDK guide](docs/NATIVE.md) and [consumer tests](native/tests) |
| Build a dashboard | [Rust widgets](examples/dashboard.rs) and [Python components](docs/README.md) |
| Package a release | [Tide and PyPI](VERSIONING.md) and [platform workflow](.github/workflows/platforms.yml) |

## Contributing

Use a recent stable Rust toolchain and a Python virtual environment.

```sh
python -m pip install -e '.[dev]'
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked --all-targets
python -m pytest -q
```

Rebuild the extension with `maturin develop --locked` after Rust changes. The [platform workflow](.github/workflows/platforms.yml) tests installed wheels outside the source tree.

[MIT license](LICENSE) · Silan Hu
