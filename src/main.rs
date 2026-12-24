fn main() -> std::process::ExitCode {
    match silantui::cli::run(std::env::args().collect()) {
        Ok(code) => std::process::ExitCode::from(code),
        Err(err) => {
            eprintln!("SilanTUI · {err:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
