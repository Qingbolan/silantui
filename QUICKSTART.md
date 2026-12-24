# SilanTUI quick start

```sh
cargo build --release --locked
./target/release/silantui --demo
./target/release/silantui /help
./target/release/silantui --help
```

Use `--demo` to explore without credentials. Explicit `/save` and `/export` still write to disk. For a separate demo directory, set `SILANTUI_HOME` to a fresh directory.

## Connect a model

Set the provider's credential in your environment before starting. The CLI accepts `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or the shared `LLM_API_KEY`. Specify the provider explicitly when using a shared key.

```sh
./target/release/silantui --provider anthropic --model claude-sonnet-4-20250514
./target/release/silantui --provider openai --model gpt-4o
./target/release/silantui --provider openai --base-url http://localhost:11434/v1 --model llama2
```

For custom endpoints the CLI uses `--api-key` or `LLM_API_KEY`. Leave both unset when using a local server without authentication. Only use a trusted endpoint. The client sends the system prompt and current conversation history with each turn. `/model` changes the model name within the selected protocol. Restart to change the provider or endpoint.

The CLI stores completed conversations as JSON in `~/.silantui/sessions` and Markdown exports alongside them. `SILANTUI_HOME` changes the CLI root. The Python `SessionManager()` retains its original `~/.ai_cli/sessions` default. Pass a directory explicitly to share sessions with the CLI.

## Interaction

- Use `--theme aurora`, `--theme ember` or `--theme paper`. The terminal's font and color support affect the result. For a color preview, use a true-color terminal with `NO_COLOR` unset.
- English is the default. Use `--lang zh` for Chinese chat labels and palette descriptions. The translation catalog also includes English, Japanese, French and Spanish. Missing strings use English.
- The live UI uses the alternate screen. `--locked` also captures mouse scrolling. `--traditional` keeps output in shell scrollback and works with redirected input.
- `--input-mode prompt` uses single-line input. Multiline input supports Ctrl+J and Shift+Enter on terminals that report modified Enter.
- `--input-label`, `--input-tips`, `--input-reserve-lines` and `--footer-offset` customize the composer.

## Shortcuts

Slash aliases expand inside SilanTUI. The CLI only resolves registered commands. Launch profiles are stored separately as entries with model and system settings in the same `commands.json` file.

```sh
./target/release/silantui --add-alias warm '/theme ember'
./target/release/silantui --list-aliases
./target/release/silantui --demo
# Type /warm then /bye
./target/release/silantui --remove-alias warm
```

To launch a profile created with Python's `CommandManager.add_command`, use `silantui --profile NAME`.
