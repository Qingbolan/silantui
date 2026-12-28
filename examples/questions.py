"""Run this example in a terminal with SilanTUI 1.5 or later."""

from time import sleep

from silantui import ModernLogger
from silantui.terminal import Table


def review(log):
    log.chapter("Evaluation")
    log.section("Run configuration")
    samples = {"Validation": ["a", "a", "b", ""], "Holdout": ["b", "c", "d"]}
    checks = {
        "Missing values": lambda rows: rows.count(""),
        "Duplicate rows": lambda rows: len(rows) - len(set(rows)),
        "Long labels": lambda rows: sum(len(row) > 32 for row in rows),
    }
    overview = Table(title="Available data")
    overview.add_column("Split")
    overview.add_column("Rows", justify="right")
    overview.add_column("Unique labels", justify="right")
    for split, rows in samples.items():
        overview.add_row(split, str(len(rows)), str(len(set(rows) - {""})))
    log.print()
    log.print(overview)
    with log.action("Review inputs", next_step="Run checks"):
        name = log.ask("Name this run", default="baseline")
        split = log.select(
            "Which split should we evaluate?", list(samples), default="Validation"
        )
        selected = log.multiselect(
            "Which checks should run?",
            list(checks),
            default=["Missing values"],
            hint="Pick one or more. Each check scans the selected split.",
        )
        rows = samples[split]
        if not log.confirm(
            "Start evaluation?",
            hint=f"{name}   /   {split}   /   {len(rows)} rows   /   {len(selected)} checks",
            default=False,
        ):
            log.info("Stopped before evaluation")
            return

    with log.action("Run checks"):
        results = []
        with log.experiment(f"{name} / {split}") as view:
            for label in selected:
                count = checks[label](rows)
                results.append(("Review" if count else "Pass", label, str(count)))
                view.metrics(
                    {"Rows": len(rows), "Checks": f"{len(results)}/{len(selected)}"}
                )
                view.details("Results", ["Status", "Check", "Findings"], results)
                sleep(0.9)  # Slow this tiny example so each update is visible.


if __name__ == "__main__":
    try:
        review(ModernLogger("review", persist=False))
    except KeyboardInterrupt:
        raise SystemExit(130) from None
