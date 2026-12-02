**Added:** `localrunner wait` reconnects after a lost connection, exits 3 when the connection is lost for good and 4 on `--timeout`; its JSON and `status --json` carry `finished`, `stopped_because`, `runner` and `moved`. `log --full`, `--grep` and `--around`; `history --wide`; `profile show`; `upgrade --plugins`; `dashboard --open`.

**Added:** the profile field `requires_env`: a runner must declare the job variables an order needs (runners older than 0.18 report no names and count as fitting). `profile check` prints a totals line, problems and `--verbose`; a field of a newer release gets a hint; `client list` shows the label and the secrets of each key.

**Changed:** `upgrade` detects how the node was launched (system unit, user unit, Windows service, by hand), restarts services through the unit, shows download progress, brings the dashboard back and says what `--compose` edits. A moved order is its own state in `history`; an order a broker recorded without a log says why instead of "not found".

**Fixed:** a cancel of an order the runner never received frees it; `rejected_runner_offline` reads as a rejection after an hour; `explain` names the runners of other brokers; the debug build of `localrunner` overflowed its stack at startup on Windows; `install.sh` names the package of a missing tool; `lr-abstractions` builds alone.

**Known limits:** `history` and `status --recent` do not list orders refused at intake (`history show <id>`, `explain` and `log` do answer for them).

**Changed:** the plugin is at 0.21.0.
