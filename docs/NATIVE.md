# SilanTUI for C and C++

[Download an SDK and build a first program](../README.md#native-sdk). The C ABI owns the boundary to Rust. The C++17 header adds move-only handles, scope-based cleanup and exceptions. SDK 1.6 adds [callable models](MODELS.md#rust-c-and-c) to the logger API. Load a named command with `silantui_llm_load` in C or `silantui::LLM` in C++. Full-screen Ratatui widgets use the Rust API.

## Choose an operation

Use SDK 1.4 or later for [numbered headings](LOGGER.md#numbered-headings). Call `chapter`, `section` and `subsection` with plain titles. Read the dotted path with `log.heading_number()` in C++ or `silantui_heading_number(log)` in C.

[Scoped actions](LOGGER.md#live-steps) require the 1.3 SDK or later. In C, pass a nullable next title and end the action with 1 for success or 0 for failure after closing its views. In C++, supply a callable. The wrapper marks exceptions as failures and rethrows them.

| Python | C++17 | C |
| --- | --- | --- |
| `ModernLogger(name)` | `ModernLogger log(name)` | `silantui_defaults`, `silantui_logger_new` |
| `banner`, `metadata`, `step` | Same method names | `silantui_banner`, `silantui_metadata`, `silantui_step` |
| [`chapter`, `section`, `subsection`](LOGGER.md#numbered-headings) | Same method names | `silantui_chapter`, `silantui_section`, `silantui_subsection` |
| `heading_number`, `current_chapter`, `current_section`, `current_subsection` | Call each as a method | Prefix each name with `silantui_` |
| `with log.action(title, next_step=next_title)` | `log.action(title, work, next_title)` | `silantui_begin_step`, `silantui_end_step` |
| `info`, `debug`, `warning`, `error`, `critical`, `exception` | Same method names | Prefix each name with `silantui_` |
| `stage`, `highlight`, `success`, `gradient_text`, `info_panel`, `error_box`, `file_saved`, `print` | Same method names | Prefix each name with `silantui_` |
| `label`, `metrics` | Same method names | `silantui_label`, `silantui_metrics` |
| `experiment` | `experiment` | `silantui_experiment_new`, `silantui_experiment_free` |
| `view.metrics`, `round`, `details`, `style`, `record` | Same method names | Prefix each method with `silantui_experiment_` |
| `expand`, `toggle`, `page`, `refresh`, `stop` | Same method names | Prefix each method with `silantui_experiment_` |
| `table`, `add_column`, `add_row`, `print(table)` | Same method names | `silantui_table`, `silantui_add_column`, `silantui_add_row`, `silantui_print_table` |
| `progress`, `progress_bar`, `tmp_progress` | Scope starts and stops the bar | Create a task with the corresponding `silantui_` function, call `silantui_progress_start`, then `silantui_progress_stop` |
| `progress.advance(task, n)` | `progress.advance(n)` | `silantui_advance(task, n)` |
| `progress.update(task, completed=3)` | `progress.update(3)` | `silantui_update(task, &done, 0, NULL, NULL, 1)` |
| `progress.tasks[task]` | `progress.state()`, `progress.description()` | `silantui_progress_state`, `silantui_progress_description` |
| `ProgressGroups`, `progress(total, groups)` | Same names | `silantui_groups_new`, `silantui_group_progress` |
| `groups.advance(name, metric)`, `groups.counts` | `groups.advance(name, metric)`, `groups.counts()` | `silantui_groups_advance`, `silantui_groups_count` |
| `stream`, `update_text` | `stream`, `update_text` | `silantui_stream`, `silantui_update_text`, `silantui_stream_stop` |
| `ModernLogger.resume(path)`, `resume_progress()` | `ModernLogger::resume(path)`, `resume_progress()` | `silantui_resume`, `silantui_resume_progress` |

Pass formatted UTF-8 strings without embedded NULs. Python's format arguments, stack inspection, traceback capture and custom Python file objects belong to the Python adapter. Supply your own exception text in C or pass a caught `std::exception` to C++. Use `to_stderr = 1` to keep stdout available for JSON.

## Ownership and errors

Initialize options with `silantui_defaults()` or `silantui::defaults()`. Options borrow strings through construction. In C, release every owned handle exactly once with its matching free function. Loggers, groups and tasks can be shared among workers. Join workers before releasing their handles. Tasks retain the writer and group counters. Getter strings are thread-local, so copy a result before calling another string getter.

C status calls return 0 on success and -1 on failure. Constructors return NULL on failure. Check `silantui_last_error()` immediately on the same thread. C++ reports failures as `std::runtime_error`. Explicitly call `stop()` to check for final write failures. Destructors perform best-effort cleanup.

Use one active progress display, experiment or stream per logger. Show parallel jobs with one grouped task. Its total must equal the sum of group sizes. One completed item advances both its group and the overall task. The group value adds a measurement such as tokens, bytes or records. See [concurrent workers](../native/tests/job.cpp) and the [C lifecycle](../native/tests/job.c).

## Interactive questions

SDK 1.5.0 introduced [live questions](LOGGER.md#interactive-questions). Rebuild both the headers and library together. C++ returns labels and throws on cancellation or missing input.

```cpp
auto name = log.ask("Run name", "baseline");
auto split = log.select("Split", {"Validation", "Holdout"}, "Validation");
auto checks = log.multiselect("Checks", {"Missing", "Range"}, std::vector<std::string>{"Range"});
bool start = log.confirm("Run checks?", false, name + " / " + split);
```

C uses zero-based indices. The string from `silantui_ask` follows the string getter lifetime. Pass a buffer of at least one index per option to `silantui_multiselect`. It returns the number written. Check `SIZE_MAX` for selection errors, NULL for text errors and a negative result for confirmation errors before acting on a response. See [the C consumer](../native/tests/job.c) for all four calls.

## Live experiments

Use the [1.5.0 SDK](../README.md#native-sdk) or later. Both examples take an existing logger and receive events directly from the running job. See [display rules and controls](LOGGER.md#live-experiments).

```cpp
#include <silantui/silantui.hpp>

void evaluate(silantui::ModernLogger& log) {
    log.label("Miss", "Myanmar");
    auto view = log.experiment("Evaluation", true);
    view.metrics({{"Stage", "Learning", "info"}});
    view.round("R0", 0, 3);
    view.round("R1", 1, 3, {{"Missing", "2"}});
    view.details("Residuals", {"Status", "Entity"},
                 {{"Miss", "Myanmar"}, {"Diff", "Turkey"}}, 1);
    view.stop();
}
```

C passes a row-major array of strings. The count after the cells is the number of rows. The final argument selects how many rows to preview.

```c
#include <silantui/silantui.h>
#include <stdio.h>

int evaluate(silantui_logger *log) {
    silantui_metric stage = {"Stage", "Learning", "info"};
    silantui_field missing = {"Missing", "2"};
    const char *columns[] = {"Status", "Entity"};
    const char *cells[] = {"Miss", "Myanmar", "Diff", "Turkey"};
    silantui_experiment *view = NULL;
    if (silantui_label(log, "Miss", "Myanmar", NULL)) goto fail;
    view = silantui_experiment_new(log, "Evaluation", 1);
    if (!view || silantui_experiment_metrics(view, &stage, 1) ||
        silantui_experiment_round(view, "R0", 0, 3, NULL, 0) ||
        silantui_experiment_round(view, "R1", 1, 3, &missing, 1) ||
        silantui_experiment_details(view, "Residuals", columns, 2, cells, 2, 1) ||
        silantui_experiment_stop(view)) goto fail;
    silantui_experiment_free(view);
    return 0;
fail:
    puts(silantui_last_error());
    silantui_experiment_free(view);
    return -1;
}
```

## Resume across languages

The [checkpoint format](LOGGER.md#save-and-resume-a-run) is shared. To finish a simple counter left by Python, keep both the transcript and its adjacent state file.

```cpp
auto log = silantui::ModernLogger::resume("evaluation.log");
if (auto pending = log.resume_progress()) {
    auto remaining = pending->total() - pending->completed();
    // Reconcile completed item IDs with your job's own storage first.
    for (uint64_t i = 0; i < remaining; ++i) {
        // Process one outstanding item here.
        pending->advance();
    }
    pending->stop();
}
```

For grouped work, use `pending->groups()` to access the recovered counters. In C, `silantui_resume_progress` succeeds with a NULL output when no task is pending. Start a recovered C task explicitly. Set `persist = 0` for disposable runs. Progress on a pipe produces a single final summary and transient tasks stay silent.

## Build and verify locally

Run these commands from the repository root after installing the matching Python wheel or using `maturin develop --locked`. The parity tests use Python 3.12.

```sh
python scripts/native.py target/sdk
cmake -S native/tests -B build/consumer -DCMAKE_PREFIX_PATH="$PWD/target/sdk" -DPython3_EXECUTABLE="$(python -c 'import sys; print(sys.executable)')"
cmake --build build/consumer --config Release
ctest --test-dir build/consumer -C Release --output-on-failure
```

The SDK uses the host Rust target and system libraries. Build locally on older Linux distributions if their glibc predates the release runner. The manylinux wheel compatibility tags apply only to Python.
