# SilanTUI contributor guide

Read [agent.md](agent.md) for the public interface and [SKU/silantui/SKILL.md](SKU/silantui/SKILL.md) for runnable integration patterns.

- Keep rendering, task state, persistence and terminal capabilities in Rust under `src/ui/logger`. Use `bindings/src` for PyO3 conversions and Python stream handling. Keep Python construction and subclass hooks in `silantui/logging`.
- Keep C ABI conversions under `native/src` and C++ ownership in the public header. Run the [native consumer tests](docs/NATIVE.md#build-and-verify-locally) after changes to any logger binding.
- Preserve the public Python and GEM-Bench contracts. Keep terminal decoration out of saved logs. Cover redirected output, narrow widths and interrupted work when changing progress behavior.
- Run `cargo test --locked --workspace --all-targets`, `maturin develop --locked` in an active virtual environment, then `python -m pytest -q`. The platform workflow also tests installed wheels from outside the checkout.
- Follow [VERSIONING.md](VERSIONING.md) for Tide, release tags and distribution checks. Keep publisher credentials out of the repository.
- Use Silan.Hu <silan.hu@u.nus.edu> for authorized commits.
