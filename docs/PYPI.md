# SilanTUI

Use the same Python logger in a terminal and a CI job. Rust renders headings, progress bars, tables and log records through a native PyO3 extension. The Python package has no runtime dependencies.

## Install

```sh
python -m pip install --only-binary=:all: "silantui>=1.2,<2"
```

A compatible wheel includes the compiled extension. Building from source requires a recent stable Rust toolchain.

## Compare experiment rounds

![Live round comparison and foldable detail rows](https://raw.githubusercontent.com/Qingbolan/silantui/v1.2.0/assets/readme/experiment.png)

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

Send updates directly from your evaluation loop. Use **d** to toggle details and **p** / **n** to change pages. Leave keyboard input off by omitting `interactive=True`. The [logger guide](https://github.com/Qingbolan/silantui/blob/v1.2.0/docs/LOGGER.md#live-experiments) covers label styles, full transcripts and CI output.

## Log a job

```python
from silantui import ModernLogger

log = ModernLogger("checks", persist=False)
log.section("Data checks")
log.step("Check records")
with log.progress_bar(3, "Records") as (progress, task):
    for value in (2, 3, 5):
        if value <= 0:
            raise ValueError("Expected a positive number")
        progress.advance(task)
log.success("All records passed")
```

Each section starts a fresh step count. The next step is numbered 01. Progress measures work within an action. When stdout is a pipe, the logger writes a final progress summary and skips cursor movement. Your application controls the process exit code.

Omit `persist=False` to save a transcript and checkpoint. Use `log.log_path` to locate the file. `ModernLogger.resume(path)` restores the display state. Store application results separately.

Subclass `ModernLogger` to add domain-specific methods. The [CI example](https://github.com/Qingbolan/silantui/blob/main/examples/ci_check.py) shows how to report configuration errors and return a failing exit code. The [agent guide](https://github.com/Qingbolan/silantui/blob/main/agent.md) includes examples for AI coding assistants.

See the [project documentation](https://github.com/Qingbolan/silantui#readme) for grouped progress, GEM-Bench integration, the Rust library and the interactive CLI.
