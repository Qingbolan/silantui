# SilanTUI

A Rust terminal toolkit with a streaming chat application, composable Ratatui widgets and a Python package. The native binary runs without Python. The Python package calls the same core through PyO3 and has no Python runtime dependencies. English is the default.

![SilanTUI running in a 100-column terminal](assets/chat.png)

[Python and CI integration](agent.md) · [AI coding skill](SKU/silantui/SKILL.md) · [Tide versioning and PyPI publishing](VERSIONING.md)

## Run locally

Use a recent stable Rust toolchain. Run from the checkout.

The [platform workflow](.github/workflows/platforms.yml) builds the CLI and tests installed Python wheels on Windows, Linux and macOS. Use a UTF-8 terminal with ANSI support, such as Windows Terminal. On Windows the native logger enables virtual terminal processing. Redirecting output to a file or pipe disables animation. The full-screen CLI waits for input or resize events while idle.

```sh
cargo run --release -- --demo
cargo run --release --example benchmark
cargo run --release --example dashboard
```

The demo replies locally and skips automatic saves. The benchmark uses sample scores. Press any key to leave the dashboard. To install the binary in Cargo's bin directory, run `cargo install --path . --locked`.

| Control | Action |
| --- | --- |
| `/`, ↑ ↓, Tab | Filter commands, move the selection and complete it |
| Enter, Ctrl+J | Send a message, insert a newline |
| ↑ on empty input | Recall earlier input |
| PgUp, PgDn, End on empty input | Review history and return to the latest response |
| Esc while streaming | Stop displaying the reply and recover the prompt for editing |
| `/theme` | Cycle Aurora, Ember and Paper |
| `/list`, `/load ID`, `/save`, `/export` | Browse sessions, resume, save or export Markdown |
| `/help`, `/exit`, `/bye` | Browse help, confirm exit or quit immediately |

[View the command palette](assets/palette.png) · [More CLI options and provider setup](QUICKSTART.md)

## Use the Rust library

Add `silantui` as a path dependency in your application. The crate re-exports Ratatui so your widgets and terminal use the same types.

```rust
use silantui::{Level, ModernLogger};

fn main() -> std::io::Result<()> {
    let mut log = ModernLogger::terminal(Level::Info);
    log.banner("Silan", "Retrieval", "Local evaluation", "slant")?;
    log.stage("Process queries")?;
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

- [Native logging](examples/benchmark.rs) writes to a terminal, file or any Rust writer. A progress handle owns the output until completion or drop.
- [Dashboard](examples/dashboard.rs) uses `LiveDisplay` to restore the terminal automatically. `UIBuilder` creates panels, tables, layouts, selectable menus, typed forms and gauges.
- [Conversation controller](src/app.rs) shares command dispatch, streaming and persistence across both CLI frontends. [ChatView](src/ui/chat.rs) renders a conversation in an existing Ratatui frame.
- [Library tests](tests/core.rs) show how to register commands, extend translations, import previous session files and render to an in-memory terminal.

![Rust logger output](assets/logger-rs.png)

## Use the Python package

To install a local 1.0.0 distribution from another repository, run `python -m pip install --only-binary=:all: --no-index --find-links /path/to/silantui/dist silantui==1.0.0`. When the release is on PyPI, the version pin alone is sufficient. See the [CI consumer](examples/ci_check.py) for a subclass that returns a failing exit status when a configuration file is invalid.

For development, build in a virtual environment with Rust installed. Maturin compiles the extension as part of installation.

```sh
python -m pip install -e '.[dev]'
python examples/benchmark.py
python examples/config_example.py
```

The Python `ModernLogger` accepts the 19 public methods of the GEM-Bench benchmark logger. Existing subclasses can keep `self.stage(...)`, `self.section(...)`, `self.table(...)`, `self.progress(...)` and `self.tmp_progress(...)`. Progress methods return a native (Progress, task_id) pair. The Rust API uses a scoped progress handle. [Compare the Python example](examples/benchmark.py) and [its output](assets/logger.png).

```python
from silantui import ModernLogger

log = ModernLogger(name="evaluation")
log.section("Retrieval")
log.step("Score three queries")
progress, task_id = log.progress(total=3, description="Scoring")
with progress:
    for _ in range(3):
        progress.advance(task_id)
log.success("Finished")
```

Rust renders the banner, panels, tables, progress, XML streams and log records. The default panel padding is zero rows and one column. The built-in banner fonts are slant, standard, small and big. Narrow terminals use the project name when the artwork would wrap.

Import Console, Progress, Table and Text from silantui.terminal. These are native objects. Code that directly accessed Rich internals needs to use the native types. Normal progress writes a single summary to pipes. Temporary progress leaves no output. The rich_tracebacks flag controls exception styling without installing a global exception hook.

A section groups related actions. Calling `section("Evaluation")` resets the counter and the next `step("Encode responses")` prints Step 01 directly below it. Use progress to count responses within that action. The optional `stage(message)` emphasizes an event and leaves the counter unchanged. See [the logger guide](agent.md) for subclassing, parallel work and recovery.

In [Ghostty](https://ghostty.org/docs/features) and [Kitty](https://sw.kovidgoyal.net/kitty/graphics-protocol/), Rust draws a rounded tab behind the selectable title. Its sloped edge curves into a thin line along the bottom of the row. Other color terminals, tmux, screen and active progress regions use a single-line color band. Narrow terminals and plain output use a text heading. Set `SILANTUI_GRAPHICS=off` to disable graphics or `SILANTUI_GRAPHICS=kitty` to opt into the Kitty graphics protocol on a compatible terminal.

Run `python examples/bench_logger.py` to measure four groups and 10,000 updates with an in-memory sink. Python live progress renders at 10 Hz with an immediate final frame. Use `progress.refresh()` for an explicit redraw. Resizing changes the active region, including the group breakdown and activity tail. Previously printed scrollback stays in terminal history.

### Save and resume a run

Python `ModernLogger()` and Rust `ModernLogger::terminal(...)` create a UTF-8 transcript under `~/.silantui/logs/` or `$SILANTUI_HOME/logs/`. The transcript contains logger output, including messages, headings, tables and progress summaries. Use `log.log_path` to locate it. Treat these files as private if your logs contain sensitive data. Set `persist=False` in Python to disable file output. Rust `ModernLogger::new(writer, level)` uses only the supplied writer unless you attach a `LogFile`.

Set `log_file=path` to choose a location. Each log rotates at 5 MiB and keeps three backups by default. Separate runs have separate files. Keep the adjacent `.log.state.json` file with the transcript when moving a run. It stores the latest section, step, elapsed time and one unfinished non-transient task including any group counts. Progress updates save at most once a second, with additional saves on start, context exit and `progress.checkpoint()`. A hard stop can lose updates since the last checkpoint.

```python
from silantui import ModernLogger

log = ModernLogger(log_file="evaluation.log")
log.section("Retrieval")
log.step("Encode queries")
with log.progress_bar(10, "Encoding") as (progress, task):
    progress.advance(task, 7)

# In a later process
log = ModernLogger.resume("evaluation.log")
pending = log.resume_progress()
if pending is not None:
    progress, task = pending
    with progress:
        remaining = progress.tasks[task].total - progress.tasks[task].completed
        progress.advance(task, remaining)
log.step("Score results")
```

Resume appends to the original transcript. A plain log without a checkpoint can be reopened for appending. Inspect `log.current_section`, `log.step_number` and, for grouped tasks, `progress.groups.counts` (name, completed, metric). Rust callers can use `LogFile::resume`, `logger.restore` and `logger.resume_progress()`. A checkpoint records display state. Persist completed item IDs and outputs separately when resuming real concurrent work, since workers can finish out of order.

Read the [Python component guides](docs/README.md) for customization.

### Comparing concurrent workloads

[Watch a GEM-Bench run](assets/gembench.mp4), [inspect the final scores](assets/gembench-scores.png) or [read its transcript](assets/gembench.log). The [replay script](examples/gembench_replay.py) uses a local GEM-Bench checkout, its Python dependencies, saved responses and a cached all-MiniLM-L6-v2 model. Use `--details PATH` to save initialization and metric logs separately. The default keeps these messages in the terminal.

Pass `ProgressGroups` as the task description to display aggregate and per-group counts. Each worker records the group and its measured value. The scheduler advances its task as usual. The group sizes must sum to the task total. On narrow terminals the single progress line stays visible.

```python
from silantui import ModernLogger
from silantui.logging import ProgressGroups

log = ModernLogger()
log.banner("GemBench", "Offline evaluation", "Two responses")
groups = ProgressGroups("Embedding", [("A", 1), ("B", 1)], "responses", "Sentences")
progress, task_id = log.progress(2, groups)
with progress:
    for name, sentences in [("A", 12), ("B", 17)]:
        groups.advance(name, sentences)
        progress.advance(task_id)
```

## Verify

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
python -m pytest -q
```

The HTTP tests use loopback servers and require no account. Rebuild the Python extension after changing Rust code.

[MIT license](LICENSE) · Silan Hu
