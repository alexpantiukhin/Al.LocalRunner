"""cargo fmt --check, one package at a time.

A single `cargo fmt --check` hands every source file to rustfmt on one command line; in a
worktree with a long path that line is too long on Windows (os error 206). One package per
call keeps it short and gives the same verdict.
"""

import json
import subprocess
import sys


def members():
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return sorted(p["name"] for p in json.loads(out)["packages"])


def main():
    failed = []
    for name in members():
        if subprocess.run(["cargo", "fmt", "--check", "-p", name]).returncode != 0:
            failed.append(name)
    if failed:
        print("rustfmt would change: " + ", ".join(failed), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
