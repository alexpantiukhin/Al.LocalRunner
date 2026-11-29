**Added:** `localrunner restart <runners> [--wait-timeout T]` drains the named runners, waits for their jobs and starts the same runners again.

**Changed:** `down --wait` no longer gives up while a runner drains its job: a limit applies only with `--wait-timeout`, and when it passes the command names the order that holds each runner. An order that waits for a runner in drain is shown as `draining`, not `offline`.

**Fixed:** an order the hub places again at the broker that returned it (`moved`) runs as a new run with its own result stream, and the hub closes an order as lost when the same `seq gap` repeats three times, instead of reconnecting forever (#203).

**Added:** `upgrade --compose FILE` sets the image tags of Docker runners in a compose file and recreates the services that have no running job; `upgrade` warns before it stops anything that a runner will be refused by the new version, and the summary names the reason.

**Fixed:** `broker update-service` on Linux and macOS replaces the service binary instead of overwriting it (no more "Text file busy"); a broker answers `not_waiting` to a withdraw of an order it no longer holds, and the hub closes such an order instead of asking every minute; a release tag off `main` is refused at once; `.github/release-notes.md` no longer turns a version-bump pull request into a full CI run.

**Changed (breaking):** a profile may leave `timeout_s`, `mem_mb` and `cpu` out; a value that neither the profile nor every step declares must come with the run (`--timeout`, `--mem`, `--cpu`), otherwise the order is refused and the message names the missing flags. A profile that left `mem_mb` or `cpu` out used to get `0` (nothing reserved, no ceiling): it now needs the flags, or the values. `--timeout` also sets the timeout of a profile that has none. A new profile key `full = "<profile>"` names the profile of the full run for a narrow one; `profile check` prints the flags a run must bring and verifies `full`. The `remove-runner` skill covers `runner remove`, `client remove` and `uninstall`.

**Changed:** the `ci-docs` profile asks for the `cargo` tag, the skills and both READMEs describe the above.
