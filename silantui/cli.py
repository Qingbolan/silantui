"""Console entry point for the same Rust CLI shipped by Cargo."""

import sys
from . import _native


class ChatApplication:
    def __init__(
        self,
        api_key=None,
        model="claude-sonnet-4-20250514",
        log_level="info",
        use_live_display=True,
        input_mode=None,
        input_label=None,
        input_tips=None,
        footer_offset=None,
        input_reserved_lines=None,
        locked=None,
    ):
        self.use_live_display = use_live_display
        self.system_prompt = None
        self._args = ["silantui", "--model", model, "--log-level", log_level]
        for flag, value in [
            ("--api-key", api_key),
            ("--input-mode", input_mode),
            ("--input-label", input_label),
            ("--input-tips", input_tips),
            ("--footer-offset", footer_offset),
            ("--input-reserve-lines", input_reserved_lines),
        ]:
            if value is not None:
                self._args.extend([flag, str(value)])
        if locked:
            self._args.append("--locked")

    def run(self):
        return self._run(self.use_live_display)

    def run_live(self):
        return self._run(True)

    def run_traditional(self):
        return self._run(False)

    def _run(self, live):
        args = self._args.copy()
        if not live:
            args.append("--traditional")
        if self.system_prompt:
            args.extend(["--system", self.system_prompt])
        return _native.run(args)


def main():
    try:
        return _native.run(sys.argv)
    except RuntimeError as error:
        print(f"SilanTUI · {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
