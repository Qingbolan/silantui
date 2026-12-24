"""Configure a local provider in an isolated temporary directory."""

from tempfile import TemporaryDirectory
from silantui.core import ConfigManager
from silantui.ui import ConfigForm


def main():
    with TemporaryDirectory() as directory:
        config = ConfigManager(directory)
        config.set_api_config("custom", base_url="http://localhost:11434/v1")
        config.add_model("llama2")
        config.set_selected_model("llama2", "custom")
        form = (
            ConfigForm("Local model", config_manager=config)
            .add_text("api.custom.base_url", "Base URL", required=True)
            .add_select(
                "models.selected", "Model", choices=config.get("models.available")
            )
        )
        form.console.print(form.render_panel())


if __name__ == "__main__":
    main()
