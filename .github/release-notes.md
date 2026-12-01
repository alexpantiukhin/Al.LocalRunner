**Changed (breaking):** `max_job_timeout_s` is required in the `[limits]` of every `runner.toml`; a runner without it is refused at start. Add it before upgrading a runner (`localrunner init` and `install/runner.toml` carry it).

**Added:** the Runners tab of a job card asks every reachable broker, in every zone, so a job that ran on or waits for another broker lists the runners of all brokers, each with its zone. A broker too old to give verdicts is named with its version and the tab suggests `localrunner upgrade`; the tab is always shown.

**Added:** the Nodes graph shows the version of every broker, machine and runner, and a runner card shows only its one active job, last.

**Fixed:** the selection of a row in the dashboard history follows the job that was clicked. The compose runner (`install/compose.yaml`) copied the binary of 0.16.0; it copies the binary of the same release as its image.

**Changed:** the plugin is at 0.19.0.
