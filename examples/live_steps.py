"""Replay three validation rounds with sample data. No files or network required."""

from time import sleep

from silantui import ModernLogger


def main():
    log = ModernLogger("validation", persist=False)
    log.chapter("Release validation")
    log.section("Source tables")
    log.subsection("Record matching")
    sources = ["Orders", "Accounts", "Invoices", "Payments", "Returns", "Inventory"]
    rounds = [
        ("R0  Baseline", [43, 50, 32, 41, 38, 50]),
        ("R1  Normalize dates", [50, 50, 45, 41, 50, 50]),
        ("R2  Resolve keys", [50, 50, 50, 50, 50, 50]),
    ]
    compare = "Compare records with the reference data"
    report = "Summarize the final round"
    with log.action("Load source tables", next_step=compare):
        with log.progress_bar(len(sources), "Tables") as (progress, task):
            for _ in sources:
                sleep(0.2)
                progress.advance(task)

    total = len(sources) * 50
    with log.action(compare, next_step=report):
        with log.experiment("Record checks") as view:
            for name, counts in rounds:
                matched = sum(counts)
                view.metrics([("Tables", len(sources)), ("Matched", matched, "success")])
                view.round(name, matched, total, {"Missing": total - matched})
                rows = [
                    ("Match" if n == 50 else "Miss", source, f"{n}/50", str(50 - n))
                    for source, n in zip(sources, counts)
                ]
                view.details("Tables", ["Status", "Source", "Correct", "Missing"], rows, preview=3)
                sleep(1.2)
                if name == rounds[1][0]:
                    view.expand(True)
                    sleep(1.4)
                    view.expand(False)

    with log.action(report):
        log.metrics({"Checked": total, "Matched": matched, "Missing": total - matched})


if __name__ == "__main__":
    main()
