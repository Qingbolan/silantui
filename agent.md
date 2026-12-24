# SilanTUI for Python, Rust, C, C++ and CI

SilanTUI is a Rust terminal toolkit. Python applications import `ModernLogger` from `silantui`. The Python wheel contains a PyO3 extension and has no runtime package dependencies. Use it for batch logs, GEM-Bench evaluations, CLI progress bars, per-worker counters and resumable transcripts.

[Repository](https://github.com/Qingbolan/silantui) · [PyPI](https://pypi.org/project/silantui/) · [Agent skill](SKU/silantui/SKILL.md) · [CI example](examples/ci_check.py) · [Rust example](examples/benchmark.rs)

## How do I link C or C++?

Download a [platform SDK](README.md#native-sdk) and use `find_package(SilanTUI 1.1 CONFIG REQUIRED)`. Link `SilanTUI::static` or `SilanTUI::silantui`. See [the API mapping](docs/NATIVE.md) and the [C](native/tests/job.c) and [C++](native/tests/job.cpp) consumers. Both use the Rust logger directly.

## How do I add logging to another repository?

Install a matching wheel in the application's own environment. For local development, supply the path to a directory of built wheels.

```sh
python -m pip install --no-index --find-links /path/to/silantui/dist --only-binary=:all: silantui==1.1.0
```

Once published, use `silantui==1.1.0` in the application lockfile or `silantui>=1,<2` as a library requirement. Verify the selected interpreter with `python -c "import silantui; print(silantui.__version__, silantui.__file__)"`. A matching wheel needs neither Rust nor Tide on the consumer machine.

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
| Group related actions | `section(title)` | Set `current_section` and reset `step_number` to zero |
| Mark an action | `step(message)` | Increment this logger's counter and print the numbered action |
| Measure completion | `progress_bar(total, description)` | Advance one counter inside a context manager |
| Show parallel work | `ProgressGroups` from `silantui.logging` | Display per-group counts with a total |
| Report an event | `info`, `warning`, `error`, `success`, `stage` | Write a message without changing the step counter |
| Present results | `table(title)`, `print(table)` | Show comparable results in columns |

## How should CI handle output and failures?

Run the [configuration check](examples/ci_check.py) in a new Python process. It returns 1 for invalid files. Printing an error alone does not change the process exit status. Redirected output includes a single completion summary. Use `persist=False` for disposable jobs. If stdout carries JSON, send logs to stderr using `Console(file=sys.stderr)` from `silantui.terminal`.

## How do I continue interrupted work?

The default logger writes a transcript and adjacent checkpoint. Keep both files private. Restore the logger with `ModernLogger.resume(path)`. Its `resume_progress()` returns a pending progress pair or `None`. Match saved application outputs to individual item IDs before retrying concurrent work.

See the [skill](SKU/silantui/SKILL.md) for grouped progress and [version guide](VERSIONING.md) for Tide and PyPI releases.
