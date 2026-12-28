---
name: silantui
description: Add SilanTUI 1.x ModernLogger to a Python, C or C++ CLI, CI job or GEM-Bench worker. Use for native Rust logging through PyO3, numbered steps, concurrent progress groups, terminal output and checkpoint recovery.
---

# Integrate SilanTUI

Identify the command entry point, its unit of work, who owns stdout and how failure reaches the caller. Preserve the host application's exit codes and scheduler.

## Choose the package

For C11 or C++17, get the matching native SDK from GitHub Releases. Use the [CMake example](../../README.md#native-sdk) and [logger API mapping](../../docs/NATIVE.md). C uses explicit start, stop and free calls. C++ scopes own their progress automatically. Share a grouped task across workers.

For Python, use the project's Python environment and lock a compatible `silantui>=1,<2` wheel. Check the loaded version and location with `python -c "import silantui as s; print(s.__version__, s.__file__)"`. For an unpublished build install the matching local wheel. Older 0.2 releases have different dependencies and APIs.

## Call a configured model or expose an MCP tool

Use SilanTUI 1.6 or later. Load `review = LLM.load("review")` from `silantui` once, then call `review(text)` for a string or iterate over `review.stream(text)`. To reuse the same command in a pipeline, run `silantui run review < input.txt` and check the exit code. See [model commands](../../docs/MODELS.md) for connection defaults and credential references.

An MCP host can launch `silantui mcp --profile review`. Its `ask` tool accepts a prompt and optional streaming flag. The configured provider receives the prompt. Keep credentials and unrelated project data out of the request. Register with a host only when requested.

## Instrument one job

Use a logger per run. Pass it into workers that share the same transcript. Subclass the public Python class to add vocabulary specific to the application. Keep actual rendering in Rust.

```python
from silantui import ModernLogger

class EvaluationLog(ModernLogger):
    def begin_split(self, split):
        self.section(f"Evaluate {split}")
        self.step("Read responses")

log = EvaluationLog("evaluation", persist=False)
log.begin_split("validation")
rows = ["A", "B"]
with log.progress_bar(len(rows), "Responses") as (progress, task):
    for row in rows:
        if not row.strip():
            raise ValueError("Empty response")
        progress.advance(task)
log.success("Validation passed")
```

With SilanTUI 1.4 or later, call `chapter`, `section`, then `subsection` with plain titles for [automatic numbering](../../docs/LOGGER.md#numbered-headings). Read `heading_number` after resume. Finish each live action before starting a new heading.

Use `section` when the subject changes. It resets the counter. `step` numbers an action, `stage` emphasizes a message without affecting that counter, and `info` records an event. A short job may only need one action and a progress bar. The logger draws the title and rule itself.

## Track a step through completion

With SilanTUI 1.3 or later, wrap work in `with log.action("Load", next_step="Evaluate"):` and nest the progress or experiment inside it. Start the next action separately. The preview reserves no number. Let exceptions propagate through the block to mark failure. Keep `step()` for one-shot messages.

## Compare rounds during a run

Use SilanTUI 1.2 or later. Open one `log.experiment` before loading inputs. Call `view.metrics` at stage changes, `view.round` for each score and `view.details` with a status in the first column. Use `view.record` for diagnostics that belong only in the saved log. Enable keyboard controls only if the view owns stdin. See [live examples](../../docs/LOGGER.md#live-experiments).

## Ask for a decision

With SilanTUI 1.5+, call `log.ask`, `log.confirm`, `log.select` or `log.multiselect` on the controlling thread. The caller waits for an answer while other workers continue. Use explicit defaults in CI, including `default=False` for opt-in actions. Do not prompt for secrets. See [the runnable example](../../examples/questions.py).

## Show parallel work

Create groups from known totals. Advance both counters from the same completion event, once per item. The second argument of `groups.advance` is an additional metric per item. The application owns concurrency.

```python
from silantui import ModernLogger
from silantui.logging import ProgressGroups

log = ModernLogger("batch", persist=False)
groups = ProgressGroups("Encode", [("A", 2), ("B", 1)], metric="Tokens")
progress, task = log.progress(3, groups)
with progress:
    for name, tokens in [("A", 6), ("B", 8), ("A", 5)]:
        groups.advance(name, tokens)
        progress.advance(task)
assert groups.counts == [("A", 2, 11), ("B", 1, 8)]
```

## Check the integration

- Test regular output and piped output. Piped progress prints a final summary. Reserve stdout for machine data by assigning `log.console = Console(file=sys.stderr)` from `silantui.terminal` when needed.
- Test one failure. An error record alone leaves the exit status unchanged. Raise the domain error or return a failing code.
- For persistent runs, omit `persist=False`, record `log.log_path` and retain its adjacent state file. Open with `ModernLogger.resume(path)`, then inspect `resume_progress()` for a pending pair. Reconcile completed item IDs with application storage before scheduling remaining work.
- For GEM-Bench, change the import first. Preserve existing `progress, task = log.progress(total, description)` and `with progress:` calls. Review any direct access to Rich internals separately.
