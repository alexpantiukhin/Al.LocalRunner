"""cargo fmt --check, one package at a time; with --fix it formats instead of checking.

A single `cargo fmt` hands every source file to rustfmt on one command line; in a worktree with a
long path that line is too long on Windows (os error 206). One package per call keeps it short
and gives the same verdict.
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
    fix = "--fix" in sys.argv[1:]
    failed = []
    for name in members():
        command = ["cargo", "fmt", "-p", name] if fix else ["cargo", "fmt", "--check", "-p", name]
        if subprocess.run(command).returncode != 0:
            failed.append(name)
    if failed:
        what = "rustfmt failed on" if fix else "rustfmt would change"
        print(what + ": " + ", ".join(failed), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
