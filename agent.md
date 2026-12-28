# SilanTUI for Python, Rust, C, C++ and CI

SilanTUI is a Rust terminal toolkit. Python applications import `ModernLogger` from `silantui`. The Python wheel contains a PyO3 extension and has no runtime package dependencies. Use it for batch logs, GEM-Bench evaluations, CLI progress bars, per-worker counters and resumable transcripts.

[Repository](https://github.com/Qingbolan/silantui) · [PyPI](https://pypi.org/project/silantui/) · [Agent skill](SKU/silantui/SKILL.md) · [CI example](examples/ci_check.py) · [Rust example](examples/benchmark.rs)

## How do I link C or C++?

Download a [platform SDK](README.md#native-sdk) and use `find_package(SilanTUI 1.6 CONFIG REQUIRED)`. Link `SilanTUI::static` or `SilanTUI::silantui`. See [the API mapping](docs/NATIVE.md) and the [C](native/tests/job.c) and [C++](native/tests/job.cpp) consumers. Both use the Rust logger directly.

## How do I add logging to another repository?

Install the [1.6.0 wheel from PyPI](https://pypi.org/project/silantui/1.6.0/) in the application's environment.

```sh
python -m pip install --only-binary=:all: silantui==1.6.0
```

Pin the application lockfile to `silantui==1.6.0` or use `silantui>=1.6,<2` as a library requirement. Verify the selected interpreter with `python -c "import silantui; print(silantui.__version__, silantui.__file__)"`. A matching wheel needs neither Rust nor Tide on the consumer machine.

## How do I extend ModernLogger?

```python
from silantui import ModernLogger

class BuildLog(ModernLogger):
    def tests(self, package):
        self.section(package)
        self.step("Run tests")

log = BuildLog("ci", persist=False)
log.tests("parser")
log.info("Collected %d tests", 2)
log.success("All tests passed")
```

Use a domain method for repeated actions. A custom constructor can accept its own keyword arguments and forward the remaining options to `super().__init__`. Pass required subclass options again to `BuildLog.resume(path, **options)`.

| Purpose | API | Effect |
| --- | --- | --- |
| Run identity | `ModernLogger(name)`, `banner(...)` | Identify the job and optionally display context |
| Number a long run (1.4+) | `chapter(title)`, `section(title)`, `subsection(title)` | Read `heading_number` for the current path, e.g. `1.1.1` |
| Group related actions | `section(title)` | Set `current_section` and reset `step_number` to zero |
| Track a step | `with log.action(title, next_step=preview)` | Mark normal exit or failure in place. The optional preview leaves numbering unchanged. |
| Mark an action | `step(message)` | Increment this logger's counter and print the numbered action |
| Measure completion | `progress_bar(total, description)` | Advance one counter inside a context manager |
| Show parallel work | `ProgressGroups` from `silantui.logging` | Display per-group counts with a total |
| Report an event | `info`, `warning`, `error`, `success`, `stage` | Write a message without changing the step counter |
| Present results | `table(title)`, `print(table)` | Show comparable results in columns |

## How do I report a running experiment?

Use `ModernLogger.experiment` with SilanTUI 1.2 or later. Open one view before the first slow call, set the current stage with `view.metrics`, and submit `view.round` and `view.details` directly from each evaluation callback. Keep large diagnostic strings in `view.record`. Enable `interactive=True` only when the view can own terminal input. See [Python](docs/LOGGER.md#live-experiments) and [C and C++](docs/NATIVE.md#live-experiments).

## Ask for a decision

With SilanTUI 1.5+, call `log.ask`, `log.confirm`, `log.select` or `log.multiselect` on the controlling thread. The caller waits for an answer while other workers continue. Use explicit defaults in CI, including `default=False` for opt-in actions. Do not prompt for secrets. See [the runnable example](examples/questions.py).

## How should CI handle output and failures?

Run the [configuration check](examples/ci_check.py) in a new Python process. It returns 1 for invalid files. Printing an error alone does not change the process exit status. Redirected output includes a single completion summary. Use `persist=False` for disposable jobs. If stdout carries JSON, send logs to stderr using `Console(file=sys.stderr)` from `silantui.terminal`.

## How do I continue interrupted work?

The default logger writes a transcript and adjacent checkpoint. Keep both files private. Restore the logger with `ModernLogger.resume(path)`. Its `resume_progress()` returns a pending progress pair or `None`. Match saved application outputs to individual item IDs before retrying concurrent work.

See the [skill](SKU/silantui/SKILL.md) for grouped progress and [version guide](VERSIONING.md) for Tide and PyPI releases.

## How do I reuse a model command?

With SilanTUI 1.6+ [model commands](docs/MODELS.md), load a configured command once with `from silantui import LLM` and `review = LLM.load("review")`. Call `review(text)`, `review.submit(text, model="fast")` or `pool.submit(review, text)` from the host application. The first two return text. The last returns a Future. For CI, pipe input to `silantui run review`. CLI replies stream to a terminal and wait for completion when redirected. Use `--stream` or `--no-stream` to override. A host can launch `silantui mcp --profile review` and call the `ask` tool. Only send approved prompt text to the model. Pass credentials through a token environment variable. Model requests are explicit and independent of the logger.
