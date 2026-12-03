# macOS

Used by `install-runner`, `up-runner`, `autostart-runner`, `down-runner`. Shell: zsh or bash.

| Item | Value |
|---|---|
| State directory | `~/.local/share/al-localrunner` (`LOCALRUNNER_STATE_DIR` overrides it); runners in `runner/<name>/` of it; only the broker service uses `/Library/Application Support/Al.LocalRunner` |
| IPC | Unix sockets in `ipc/` of the state directory (closed to the user, 0700): `hub-<user>.sock`, `runner-<user>-<name>.sock`, `broker.sock`, `broker-admin.sock`; broker service: `ipc/broker.sock` of its state directory (group `_allocalrunner`); the path must stay under the 104-byte socket limit |
| Runner as an OS service | `sudo localrunner autostart on runner <name> --service --state-dir <state>` (in the user's terminal the command asks and runs `sudo` itself; without a terminal or with `--no-elevate` it prints the exact line): LaunchDaemon `/Library/LaunchDaemons/com.al-localrunner.runner-<name>.plist`, `UserName` the installing user; survives logout and starts at boot, but has no GUI session (no simulators, no keychain). The service runs as the user, so `down` and `reload` reach it (`down` drains it; it then stays stopped). A `launchctl` stop kills running jobs without a drain. The notes about stopping without a drain and the checks of `runner.toml` (`env:` secrets, which the LaunchDaemon does not see; a `docker` tag) are printed before the rights are asked for and in `--dry-run`. The LaunchDaemon runs as the user, so a secret of a service runner is `from = "file:/absolute/path"` readable by that user only (`chmod 600`; the command warns about a looser mode). `up` does not start a second copy of an installed service runner and prints `sudo launchctl kickstart -k system/com.al-localrunner.runner-<name>`; `upgrade` starts it again itself after one `sudo` prompt (`--yes` agrees, also without a terminal if `sudo` needs no password), within 5 minutes, and otherwise ends with exit code 1 and the same command |
| Process-tree kill | own process group, `killpg` then SIGKILL after a grace period |
| Free memory and CPU | `vm_stat` (free + inactive + speculative pages), `sysctl -n hw.ncpu` |

## ci runner
1. Download `actions-runner-osx-arm64-<ver>.tar.gz` (Apple Silicon) or `osx-x64` (Intel) from the `actions/runner` releases; unpack into `<state>/github-runners/ci-1`.
2. Clear quarantine: `xattr -dr com.apple.quarantine <dir>`.
3. `./config.sh --url <repo-url> --token <token> --name <host>-ci-1 --labels al-ci --unattended --replace`.
4. Start as a LaunchAgent in the user GUI domain (`~/Library/LaunchAgents/al.localrunner.ci-1.plist`, `ProgramArguments` = `<dir>/run.sh`, `KeepAlive`, `EnvironmentVariables` with PATH), load with `launchctl bootstrap gui/$(id -u) <plist>`. Do not use a LaunchDaemon: it runs outside the user session and loses the keychain, the toolchains and the simulators.
5. Ready when the newest `_diag/Runner_*.log` contains "Listening for Jobs".
6. Count the load of its jobs in the pool, so the broker does not overbook the machine (Actions jobs run outside the broker). Ask the owner how many cores and how much memory one job of this runner takes and which tags its workflows hold alone (for example `android-emulator`). Write `<dir>/hooks/job-started.sh` (`#!/bin/sh`, executable): `'<localrunner>' reserve take actions-ci-1 --mem <SIZE> --cpu <N> [--tag <T>] [--exclusive <T>] --ttl 6h >/dev/null 2>&1; exit 0`, and `<dir>/hooks/job-completed.sh`: `'<localrunner>' reserve release actions-ci-1 >/dev/null 2>&1; exit 0`. Add `ACTIONS_RUNNER_HOOK_JOB_STARTED=<dir>/hooks/job-started.sh` and `ACTIONS_RUNNER_HOOK_JOB_COMPLETED=<dir>/hooks/job-completed.sh` to `<dir>/.env` and restart the runner (runner 2.300.0 or newer). A hook that fails fails the job, hence `exit 0`: a stopped broker must not stop a workflow, and a reservation never released lapses by itself after `--ttl`. `localrunner reserve list` shows what is held.

## Stop
`launchctl bootout gui/$(id -u)/al.localrunner.ci-1`; wait about 30 seconds before the next start.

## Notes
- Run the daemon under `caffeinate -i` while a job is active so the machine does not sleep.
- Android emulators on Apple Silicon use arm64 system images with HVF; an x86 image will not run. Xcode and simulator jobs are the consumer profile concern, not the core.
- Gatekeeper may block freshly downloaded binaries: the `xattr` step above is required for the runner and for any binary the daemon installs.
