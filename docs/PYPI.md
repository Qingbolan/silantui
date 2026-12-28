# SilanTUI

Use the same Python logger in a terminal and a CI job. Rust renders headings, progress bars, tables and log records through a native PyO3 extension. The Python package has no runtime dependencies.

## Install

```sh
python -m pip install --only-binary=:all: "silantui>=1.6,<2"
```

A compatible wheel includes the compiled extension. Building from source requires a recent stable Rust toolchain.

## Stream a model reply

![A Python MCP client streams a class balance review from a local example endpoint](https://raw.githubusercontent.com/Qingbolan/silantui/v1.6.0/assets/readme/mcp.gif)

To use the optional model features, configure a trusted endpoint once. Replace the example URL and model ID, then set `LAB_TOKEN` in your environment. SilanTUI stores the variable name and reads the token when you load a model.

```sh
silantui configure --base-url https://models.example.org/v1 --token-env LAB_TOKEN --model fast
silantui command review --system "Explain the imbalance and suggest a next step."
silantui run review "96 samples in A, 32 in B."
```

```python
from silantui import LLM

review = LLM.load("review")
answer = review("96 samples in A, 32 in B.")
for fragment in review.stream("Both classes now have 64 samples."):
    print(fragment, end="", flush=True)
```

Terminal output streams by default. Use `--no-stream` for a complete answer or `--stream` in a pipeline. See the [model guide](https://github.com/Qingbolan/silantui/blob/v1.6.0/docs/MODELS.md) for Anthropic, OpenAI-compatible servers, trusted environment files and concurrent calls.

## Share a tool with an assistant

Use `silantui mcp install claude` from a Claude Code project or `silantui mcp install codex` for Codex. The host keeps its primary model and can call the `ask` tool on the `silantui` server. Other clients can start `silantui mcp` over stdio. Approve only prompts you intend to send to the configured service. [Check or remove the registration](https://github.com/Qingbolan/silantui/blob/v1.6.0/README.md#mcp-for-claude-code-and-codex).

## Ask a question during a run

![Choose validation checks and confirm the run](https://raw.githubusercontent.com/Qingbolan/silantui/v1.6.0/assets/readme/questions.gif)

```python
from silantui import ModernLogger

log = ModernLogger("validation", persist=False)
with log.action("Review inputs"):
    name = log.ask("Run name", default="baseline")
    split = log.select("Split", ["Validation", "Holdout"], default="Validation")
    checks = log.multiselect("Checks", ["Missing", "Duplicates"], default=["Missing"])
    ready = log.confirm("Run checks?", default=False, hint=f"{name} / {split}")
```

Use the arrow keys to move, Space to toggle and Enter to submit. The active view returns after the question. In a pipe, supply explicit defaults to avoid `EOFError`. [See the interactive example](https://github.com/Qingbolan/silantui/blob/v1.6.0/examples/questions.py).

## Follow a job

![Six tables moving through three rounds of validation](https://raw.githubusercontent.com/Qingbolan/silantui/v1.6.0/assets/readme/actions.gif)

```python
from silantui import ModernLogger

log = ModernLogger("checks", persist=False)
log.chapter("Release validation")  # 1
log.section("Source tables")       # 1.1
log.subsection("Record matching")  # 1.1.1
with log.action("Check records", next_step="Report results"):
    with log.progress_bar(3, "Records") as (progress, task):
        for value in (2, 3, 5):
            if value <= 0:
                raise ValueError("Expected a positive number")
            progress.advance(task)
with log.action("Report results"):
    log.metrics({"Checked": 3})
```

SilanTUI 1.4 numbers [chapters, sections and subsections](https://github.com/Qingbolan/silantui/blob/v1.6.0/docs/LOGGER.md#numbered-headings) automatically. Ghostty and Kitty display a rounded chapter tab. Read the current path with `log.heading_number`. Each heading restarts steps at 01.

The terminal shows `❯` for work in progress and `○` for the next action. A normal return leaves `✓`. An exception or interrupt leaves `×` and propagates. Pipes get plain headings and a final progress summary. [Run the example](https://github.com/Qingbolan/silantui/blob/v1.6.0/examples/live_steps.py) with sample data.

## Compare experiment rounds

![Live round comparison and foldable detail rows](https://raw.githubusercontent.com/Qingbolan/silantui/v1.6.0/assets/readme/experiment.png)

```python
from silantui import ModernLogger

log = ModernLogger("validation", log_file="validation.log")
with log.experiment("Validation", interactive=True) as view:
    view.metrics({"Stage": "Checking results"})
    view.round("R0", 0, 3)
    view.round("R1", 1, 3)
    view.details("Issues", ["Status", "Entity"],
                 [("Miss", "Myanmar"), ("Diff", "Luxembourg")], preview=1)
```

Send updates directly from your evaluation loop. Use **d** to toggle details and **p** / **n** to change pages. Leave keyboard input off by omitting `interactive=True`. The [logger guide](https://github.com/Qingbolan/silantui/blob/v1.6.0/docs/LOGGER.md#live-experiments) covers label styles, full transcripts and CI output.

## Logs and recovery

Omit `persist=False` to save a transcript and checkpoint. Use `log.log_path` to locate the file. `ModernLogger.resume(path)` restores the display state. Store application results separately.

Subclass `ModernLogger` to add domain-specific methods. The [CI example](https://github.com/Qingbolan/silantui/blob/main/examples/ci_check.py) shows how to report configuration errors and return a failing exit code. The [agent guide](https://github.com/Qingbolan/silantui/blob/main/agent.md) includes examples for AI coding assistants.

See the [project documentation](https://github.com/Qingbolan/silantui#readme) for grouped progress, GEM-Bench integration, the Rust library and the interactive CLI.
