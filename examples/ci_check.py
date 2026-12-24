"""Run a CI check on JSON configuration files and report all failures."""

import argparse
import json
from pathlib import Path

from silantui import ModernLogger


class CheckLogger(ModernLogger):
    def report(self, failures, total):
        if failures:
            self.error("%d of %d files failed", failures, total)
        else:
            self.success("All configuration files passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    paths = parser.parse_args().files
    log = CheckLogger("ci", persist=False)
    log.section("Configuration checks")
    log.step("Read JSON objects")
    failures = 0
    with log.progress_bar(len(paths), "Files") as (progress, task):
        for path in paths:
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                if not isinstance(data, dict):
                    raise ValueError("Expected a JSON object")
            except (OSError, ValueError) as exc:
                failures += 1
                log.error("%s — %s", path, exc)
            progress.advance(task)

    log.report(failures, len(paths))
    return int(failures > 0)


if __name__ == "__main__":
    raise SystemExit(main())
