# ModernLogger reference

Rust renders the banner, panels, tables, progress, XML streams and log records. The default panel padding is zero rows and one column. The built-in banner fonts are slant, standard, small and big. Narrow terminals use the project name when the artwork would wrap.

Import Console, Progress, Table and Text from silantui.terminal. These are native objects. Code that directly accessed Rich internals needs to use the native types. Normal progress writes a single summary to pipes. Temporary progress leaves no output.

A section groups related actions. Calling `section("Evaluation")` resets the counter. The next `step("Encode responses")` prints a numbered marker after a blank line. Steps share the left edge of the top-level tab, progress bars and result tables. Wrapped step descriptions align with the first word of the action. Use progress to count responses within that action. The optional `stage(message)` emphasizes an event and leaves the counter unchanged. See [the logger guide](../agent.md) for subclassing, parallel work and recovery.

In [Ghostty](https://ghostty.org/docs/features) and [Kitty](https://sw.kovidgoyal.net/kitty/graphics-protocol/), Rust draws a rounded tab behind the selectable title. Its sloped edge curves into a thin line along the bottom of the row. Other color terminals, tmux, screen and active progress regions use a single-line color band. Narrow terminals and plain output use a text heading. Set `SILANTUI_GRAPHICS=off` to disable graphics or `SILANTUI_GRAPHICS=kitty` to opt into the Kitty graphics protocol on a compatible terminal.

Run `python examples/bench_logger.py` to measure four groups and 10,000 updates with an in-memory sink. Python live progress renders at 10 Hz with an immediate final frame. Use `progress.refresh()` for an explicit redraw. Resizing changes the active region, including the group breakdown and activity tail. Previously printed scrollback stays in terminal history.

## Numbered headings

Available since SilanTUI 1.4.0. Pass titles without numbers. A logger starts with unnumbered sections until its first `chapter()` call.

The top level uses a one-row tab with a rounded left edge and a sloped right edge. In a numbered run, only chapters use the tab. A section gets a bold title and a thin rule. A subsection has a muted number and a regular title. Both align with the tab's outer edge and the step markers. The first subsection sits directly below its section. A blank line separates each new section and each action from the preceding block.

```python
from silantui import ModernLogger

log = ModernLogger("evaluation", persist=False)
log.chapter("Learn")              # 1
log.section("Published charts")   # 1.1
log.subsection("Source")          # 1.1.1
log.step("Inspect the schema")    # 01
log.subsection("Entities")        # 1.1.2
log.step("Match countries")       # 01
log.section("Replay")             # 1.2
log.chapter("Verify")             # 2
log.section("Checks")             # 2.1
assert log.heading_number == "2.1"
```

Each heading resets its descendants and the local step counter. A subsection requires both a chapter and a section. Finish a running `action()` before changing headings. A stage, progress update or next-step preview never advances heading numbers.

Use `heading_number` for the dotted path and `current_chapter`, `current_section` and `current_subsection` for the original titles. An inactive level returns an empty string. The transcript includes the numbers, and `ModernLogger.resume(path)` restores the current path and step. Older checkpoints resume with unnumbered sections.

## Live steps

Use `action` in SilanTUI 1.3 or later when the work has a clear lifetime. The existing `step(message)` remains a one-shot marker. Both share the same counter.

```python
from silantui import ModernLogger

log = ModernLogger("training", persist=False)
log.section("Published charts")
charts = ["A", "B"]
with log.action("Read charts", next_step="Check results"):
    with log.progress_bar(len(charts), "Charts") as (progress, task):
        for chart in charts:
            progress.advance(task)
with log.action("Check results"):
    log.metrics({"Charts": len(charts)})
```

The terminal shows `❯ 01` while the action runs and a muted `○ 02` for a known next action when space permits. The preview never increments the counter. Normal exit leaves `✓ 01`. An exception or keyboard interrupt leaves `× 01` and propagates. A check means the action returned normally, regardless of the scores it reported. Keep one action open per console and close its progress or experiment before exiting it. Redirected output retains plain numbered headings and reports failures. Saved logs record both the heading and outcome without cursor movement or preview rows.

## Interactive questions

Available since 1.5.0. Run [the example](../examples/questions.py) with `python examples/questions.py`.

![A live step asks for a name, a split, a set of checks and confirmation](../assets/readme/questions.gif)

SilanTUI uses a moving highlight on the active question or experiment heading. An idle tick updates just the heading. The highlight stops on completion and stays out of transcripts. Set `SILANTUI_MOTION=off` to disable the highlight. The elapsed clock and progress counters still update.

Framed tables expand by default. Pass `expand=False` for a compact table. Logger output reserves the same outer columns for a table, dialog, panel or progress track. A nested table uses the space inside its parent panel without adding another logger margin. The first and last columns of expanded reports align with the outside edges unless you specify a justification.

Call questions in order on the controlling thread. Each call returns an answer before the next line runs. Other workers keep running. A dialog uses the same width and margins as the live view. It temporarily takes over the experiment shortcuts and restores the latest progress or experiment frame on exit. Use one console and one question at a time.

```python
from silantui import ModernLogger

log = ModernLogger("evaluation", persist=False)
with log.action("Review settings"):
    name = log.ask("Run name", default="baseline")
    split = log.select("Choose a split", ["Validation", "Holdout"], default="Validation")
    checks = log.multiselect(
        "Choose checks", ["Missing", "Duplicate", "Range"],
        default=["Missing"], min_selected=1, max_selected=2,
    )
    approved = log.confirm("Start evaluation?", default=False,
                           hint=f"{name} / {split} / {len(checks)} checks")
if approved:
    log.step("Start evaluation")
```

| Method | Keys | Python result |
| --- | --- | --- |
| `ask` | Type or paste, edit with arrows, Home, End and Backspace. Enter accepts the line or default. | `str` |
| `select` | ↑ ↓ move, Enter accepts. Home and End jump to the first or last item. | One label |
| `multiselect` | ↑ ↓ move, Space toggles, Enter validates the limits. | Labels in display order |
| `confirm` | Y or N answers immediately. Arrows switch focus and Enter accepts it. Initial focus is No unless overridden. | `bool` |

Use distinct, nonempty labels. All methods accept an optional `hint`. By default a multiselect requires one or more choices. Use `min_selected=0, default=[]` to allow an empty result in unattended runs.

Esc and Ctrl+C raise `KeyboardInterrupt`. Redirected input or output uses an explicit default immediately, or raises `EOFError` if none was supplied. The logger displays a short receipt in the terminal. It does not write questions or answers to the saved transcript or checkpoint. Input is visible on screen. Keep secrets out of the dialog.

## Live experiments

Live views leave a blank line below the title and above a separate detail table when space permits. Short terminals reclaim those lines for results and paging.

Live experiments require SilanTUI 1.2 or later. Call them inside the experiment as results arrive. A terminal shows the stage and elapsed time during long operations. Redirected output gets one final view when the context exits.

```python
from silantui import ModernLogger

log = ModernLogger("evaluation", log_file="evaluation.log")
log.label("Miss", "Myanmar")
log.metrics([("Dataset", "VDEM"), ("Charts", 10, "info")])

with log.experiment("Residual algebra", interactive=True) as view:
    view.metrics({"Stage": "Preparing inputs"})
    view.style("Review", "bold blue")
    view.round("R0", 0, 3, {"Missing": 3})
    view.metrics([("Stage", "Learning", "info"), ("Charts", 10)])
    view.round("R1", 1, 3, {"Missing": 2})
    view.details(
        "Residuals", ["Status", "Entity", "ID"],
        [("Miss", "Myanmar", "p115"), ("Review", "Turkey", "p176")],
        preview=1,
    )
    view.record("Full diagnostic expression for p115")
```

- `label` and `metrics` work independently. Metric groups accept a dictionary or a sequence of `(name, value)` and `(name, value, style)` tuples. Each call to `view.metrics` replaces the current group.
- `round(name, correct, total, fields)` compares correct counts with the previous round when totals match. Consecutive updates with the same name replace the current row. A new round clears the old details. Extra columns follow the latest dictionary or sequence of name-value pairs.
- `details` takes string headers and rows of matching length. The first column selects the label color. The preview defaults to five rows. Set `preview=0` to start closed. Narrow terminals prioritize the first two columns.
- On a terminal, `interactive=True` enables **d** or **Space** to toggle details and **p** / **n** to page through long lists. Leave it off when the application owns stdin. All bindings support `expand(True)`, `toggle()`, `page(1)`, `page(-1)` and `refresh()`.
- Keep one live view on the console. Use `log.info` for events above the view. With persistence enabled, the transcript includes all submitted detail rows and `record` payloads. The latter stay off screen. A context manager or explicit `stop()` releases the console.

Labels and data are literal text. The theme uses amber for `Miss`, violet for `Diff`, cyan for `Extra` and mint for `Match`. Override a standalone label with `log.label("Review", "Myanmar", style="bold blue")` or style a detail label with `view.style`. Other choices include `warning`, `error`, `success`, `info`, `dim` and `#RRGGBB`. Labels remain readable with `NO_COLOR`. See [C and C++ examples](NATIVE.md#live-experiments).

## Python subclasses and exceptions

You can combine `ModernLogger` with `abc.ABC`. If a subclass still has abstract methods, construction raises `TypeError` before `__init__` runs or a log file opens.

Call `log.exception(message)` inside an `except` block to include the current traceback. The `rich_tracebacks` flag controls styling. SilanTUI leaves `sys.excepthook` in the application's control and does not dump local variables. Uncaught exceptions follow the application's usual handling.

```python
from silantui import ModernLogger

log = ModernLogger(persist=False)
try:
    with open("results.json", encoding="utf-8") as file:
        results = file.read()
except OSError:
    log.exception("Could not read results.json")
```

## Save and resume a run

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

Read the [Python component guides](README.md) for customization.

## Comparing concurrent workloads

[Watch a GEM-Bench run](../assets/gembench.mp4), [inspect the final scores](../assets/gembench-scores.png) or [read its transcript](../assets/gembench.log). The [replay script](../examples/gembench_replay.py) uses a local GEM-Bench checkout, its Python dependencies, saved responses and a cached all-MiniLM-L6-v2 model. Use `--details PATH` to save initialization and metric logs separately. The default keeps these messages in the terminal.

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
