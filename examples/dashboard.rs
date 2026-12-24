//! A dashboard composed entirely with the native toolkit. Press any key to exit.
use crossterm::event::{self, Event};
use silantui::{LiveDisplay, UIBuilder, ratatui::prelude::*};
fn main() -> std::io::Result<()> {
    let ui = UIBuilder::default();
    let mut term = LiveDisplay::start(false)?;
    loop {
        term.draw(|frame| {
            let areas = ui
                .layout(Direction::Vertical)
                .section("title", Constraint::Length(3))
                .section("models", Constraint::Min(5))
                .section("progress", Constraint::Length(1))
                .split(frame.area());
            frame.render_widget(
                ui.panel("Benchmark", "Press any key to close").build(),
                areas["title"],
            );
            let table = ui
                .table("Retrieval")
                .add_column("Metric", Constraint::Fill(1))
                .add_column("Score", Constraint::Length(10))
                .add_row(["Precision", "0.92"])
                .add_row(["Recall", "0.87"])
                .build();
            frame.render_widget(table, areas["models"]);
            frame.render_widget(ui.progress(1.), areas["progress"]);
        })?;
        if let Event::Key(_) = event::read()? {
            break Ok(());
        }
    }
}
