use silantui::{Level, ModernLogger};
use std::{thread, time::Duration};

fn main() -> std::io::Result<()> {
    let mut log = ModernLogger::terminal(Level::Info);
    log.banner(
        "GemBench",
        "Evaluation workspace",
        "Three queries scored against two retrieval metrics.",
        "slant",
    )?;
    log.stage("01   Process queries")?;
    log.section("Retrieval")?;
    log.step("Score three queries")?;
    {
        let mut progress = log.progress(3, "Scoring");
        for _ in 0..3 {
            thread::sleep(Duration::from_millis(350));
            progress.advance(1)?;
        }
    }
    log.step("Summarize precision and recall")?;
    let table = log
        .table("Retrieval scores")
        .add_column("Metric")
        .add_column("Score")
        .add_row(["Precision", "0.92"])
        .add_row(["Recall", "0.87"]);
    log.print_table(&table)?;
    log.success("Evaluation complete")
}
