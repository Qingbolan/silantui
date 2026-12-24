"""Project one Tide coordinate into the Rust workspace and Python distribution."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def resolve():
    head = command("git", "rev-parse", "HEAD")
    receipt = os.environ.get("TIDE_RECEIPT")
    if receipt:
        build = json.loads(receipt)
        if build["commit"] != head:
            raise SystemExit("Tide receipt belongs to a different commit")
        version = build["version"]
    else:
        if command("git", "rev-parse", "--is-shallow-repository") != "false":
            raise SystemExit("Tide requires the complete history and release tags")
        if command("tide", "--version") != "tide 1.0.0":
            raise SystemExit("Install Tide 1.0.0 as described in VERSIONING.md")
        version = command("tide", "mark", "--local-only")
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise SystemExit(f"Invalid Tide coordinate {version!r}")
    return {"version": version, "commit": head}


def project(version, check):
    fields = {
        "Cargo.toml": (r'(?m)^(\[workspace\.package\]\nversion = )"[^"]+"', 1),
        "Cargo.lock": (r'(?m)^(name = "silantui(?:-python)?"\nversion = )"[^"]+"', 2),
        "resources/config.json": (r'(?m)^(    "version": )"[^"]+"', 1),
    }
    changes = {}
    for name, (pattern, expected) in fields.items():
        path = ROOT / name
        old = path.read_text(encoding="utf-8")
        new, count = re.subn(pattern, rf'\g<1>"{version}"', old)
        if count != expected:
            raise SystemExit(f"Unexpected version fields in {name}")
        if old != new:
            changes[path] = new
    if check and changes:
        raise SystemExit("Stale Tide version in " + ", ".join(p.name for p in changes))
    for path, text in changes.items():
        path.write_text(text, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["show", "sync", "check", "receipt"])
    args = parser.parse_args()
    build = resolve()
    if args.command in ("sync", "check"):
        project(build["version"], check=args.command == "check")
    print(json.dumps(build) if args.command == "receipt" else build["version"])


if __name__ == "__main__":
    main()
