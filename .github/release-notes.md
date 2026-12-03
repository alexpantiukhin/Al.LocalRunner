**Added:** `submit` waits up to 5 s for the broker's verdict and prints a refusal itself (exit code 1, no job id); `--no-intake-check` restores the immediate job id; `history` and `status --recent` list the orders refused at intake. A waiting order in `status` names a typical wait next to the upper bound when the finished runs of the profiles ahead allow it.

**Added:** profiles: `[defaults] prelude` is put before every command; a step takes `requires_env` (the job needs the union with the profile's); `profile check --strict` fails on warnings; `down all`. A job that fails while a step reports a full disk ends `disk_insufficient`. `upgrade` names the online runners older than 0.18 that report no secret and variable names.

**Changed:** an unknown flag of a newer release names the installed version and `localrunner upgrade`; `upgrade` does not download the version that is already installed; `upgrade --yes` also covers the rights prompt for restarting runner services and the relaunch keeps `--no-elevate`. Test builds use line-table debug info and fewer test binaries; `rust-fmt` runs per package, so it works in worktrees with long paths on Windows; `rust-unit` peaks at about 2.3 GB.

**Fixed:** on Windows only the first line of a multi-line command ran under `cmd`; the lines are now run in turn.

**Known limits:** `upgrade` hanging on a node with systemd units (#281) could not be reproduced on 0.21.x; the likely cause is fixed, and a report with the broker log is welcome.

**Changed:** the plugin is at 0.22.0.
