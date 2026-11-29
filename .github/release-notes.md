**Changed (breaking):** a profile may leave `timeout_s`, `mem_mb` and `cpu` out; a value that neither the profile nor every step declares must come with the run (`--timeout`, `--mem`, `--cpu`), otherwise the order is refused and the message names the missing flags. A profile that left `mem_mb` or `cpu` out used to get `0` (nothing reserved, no ceiling): it now needs the flags, or the values. `--timeout` also sets the timeout of a profile that has none. A new profile key `full = "<profile>"` names the profile of the full run for a narrow one; `profile check` prints the flags a run must bring and verifies `full`. A binary older than this one rejects a profiles file that has `full`: upgrade before you add it.

**Added:** `upgrade --compose FILE` sets the image tags of Docker runners in a compose file and recreates the services that have no running job; `upgrade` warns before it stops anything that a runner will be refused by the new version, and the summary names the reason.

**Added:** the `remove-runner` skill covers `runner remove`, `client remove` and `uninstall`; `up-runner` names `hub join`, `status-runner` names `logging reload`, `run` and `repo-setup` tell how to pick the smallest profile and the values of a narrow run.

**Fixed:** `broker update-service` on Linux and macOS replaces the service binary instead of overwriting it (no more "Text file busy"); a broker answers `not_waiting` to a withdraw of an order it no longer holds, and the hub closes such an order instead of asking every minute; a release tag off `main` is refused at once; `.github/release-notes.md` no longer turns a version-bump pull request into a full CI run.

**Changed:** the `ci-docs` profile asks for the `cargo` tag.
