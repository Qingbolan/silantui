<h1 align="center">
  <img src="assets/readme/silantui.svg" alt="SilanTUI" width="360">
</h1>

<p align="center">
  <strong>Live progress, readable logs, and interactive terminals for Python and Rust.</strong><br>
  Follow parallel jobs in one terminal. Keep a clean transcript in CI.
</p>

<p align="center">
  <a href="https://github.com/Qingbolan/silantui/actions/workflows/platforms.yml"><img alt="Platform tests" src="https://github.com/Qingbolan/silantui/actions/workflows/platforms.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/Qingbolan/silantui/releases"><img alt="GitHub release" src="https://img.shields.io/github/v/release/Qingbolan/silantui?color=328c78&amp;label=release"></a>
  <a href="https://pypi.org/project/silantui/"><img alt="PyPI version" src="https://img.shields.io/pypi/v/silantui?color=447cc4"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-59667c"></a>
</p>

<p align="center">
  <a href="#quickstart">Quickstart</a> ·
  <a href="#parallel-jobs">Parallel jobs</a> ·
  <a href="#rust">Rust</a> ·
  <a href="#interactive-cli">CLI</a> ·
  <a href="#coding-agents">Coding agents</a> ·
  <a href="docs/LOGGER.md">Logger reference</a>
</p>

![Four GEM-Bench workers processing 400 responses while warnings and completion events appear below the progress bars](assets/readme/live.gif)

<p align="center">
  <sub>GEM-Bench · 400 saved responses · 4 workers · accelerated terminal replay</sub><br>
  <a href="assets/readme/progress.png">Still image</a> ·
  <a href="assets/gembench.mp4">Full recording</a> ·
  <a href="assets/gembench.log">Plain log</a> ·
  <a href="examples/gembench_replay.py">Source</a>
</p>

SilanTUI keeps live counters and worker messages together. In the run above, one response was too short to score. The warning stays visible while the other workers finish. The final table accounts for all 399 eligible responses.

- **Python** — Import a subclassable `ModernLogger`. PyO3 connects it to the Rust renderer. Wheels have zero Python runtime dependencies.
- **Rust** — Write to a terminal or any `std::io::Write` sink. Compose tables, menus, forms and dashboards with Ratatui.
- **CI** — Redirect stdout to get one final progress summary. Temporary progress disappears. Keep a transcript and checkpoint when a run spans processes.

## Quickstart

Install the [1.0.0 release](https://github.com/Qingbolan/silantui/releases/tag/v1.0.0) in a fresh Python environment. Pip picks the matching wheel for CPython 3.8+ on Linux or macOS (x86-64 and Arm64) and Windows (x86-64). No Rust toolchain or GitHub CLI is needed.

```sh
python -m pip install --no-index --find-links https://github.com/Qingbolan/silantui/releases/expanded_assets/v1.0.0 silantui==1.0.0
```

<details>
<summary>Offline install and source builds</summary>

Download a compatible wheel from [Releases](https://github.com/Qingbolan/silantui/releases) or use the GitHub CLI to let pip select it locally.

```sh
gh release download v1.0.0 -R Qingbolan/silantui -p '*.whl' -D wheels
python -m pip install --no-index --find-links wheels silantui==1.0.0
```

With Git and stable Rust installed, build the tagged source directly.

```sh
python -m pip install "silantui @ git+https://github.com/Qingbolan/silantui.git@v1.0.0"
```

</details>

### Your first job

```python
from silantui import ModernLogger

log = ModernLogger("dataset", persist=False)
log.section("Validation")
log.step("Read records")

rows = ["Paris", "", "Singapore"]
with log.progress_bar(len(rows), "Records") as (progress, task):
    for number, row in enumerate(rows, start=1):
        if not row.strip():
            log.warning("Empty record at row %d", number)
        progress.advance(task)

log.step("Report results")
log.info("%d records checked", len(rows))
```

A **section** groups related work. A **step** names one action and starts at 01 in each section. **Progress** counts items inside that action. Use `stage()` for emphasis and `info()` for events. Both leave the step counter unchanged.

Try the [complete Python example](examples/benchmark.py) or [subclass the logger](examples/ci_check.py) to give a build its own reporting methods. The [GEM-Bench contract test](tests/test_bindings.py) covers all 19 original logger methods.

## Parallel jobs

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

Python live progress refreshes at 10 Hz with an immediate final frame. The active region adapts to terminal size changes. In Ghostty and Kitty, the one-row section tab is drawn behind selectable text. Other color terminals use a compact band. Set `SILANTUI_GRAPHICS=off` to disable graphics.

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

## Rust

Add the tagged crate with `cargo add silantui --git https://github.com/Qingbolan/silantui.git --tag v1.0.0`. The standalone binary runs without Python.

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
| Replace a GEM-Bench import | [Python example](examples/benchmark.py) and [logger contract](tests/test_bindings.py) |
| Report a CI failure | [CheckLogger](examples/ci_check.py) and [downstream test](tests/test_ci_consumer.py) |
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
