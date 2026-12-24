"""A small, offline evaluation run using the GEM-Bench logger interface."""

from time import sleep

from silantui import ModernLogger


class Benchmark(ModernLogger):
    def run(self):
        self.banner(
            "GemBench",
            "Evaluation workspace",
            "Three queries scored against two retrieval metrics.",
        )
        self.stage("01   Process queries")
        self.section("Retrieval")
        self.step("Score three queries")
        progress, task_id = self.progress(3, "Scoring")
        with progress:
            for _ in range(3):
                sleep(0.35)
                progress.advance(task_id)
        self.step("Summarize precision and recall")
        table = self.table("Retrieval scores")
        table.add_column("Metric")
        table.add_column("Score", justify="right")
        table.add_row("Precision", "0.92")
        table.add_row("Recall", "0.87")
        self.print(table)
        self.success("Evaluation complete")


if __name__ == "__main__":
    Benchmark(name="evaluation").run()
