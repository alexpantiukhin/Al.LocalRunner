**Added:** `localrunner reserve take|release|list`: a reservation holds memory, cores and tags of the pool like a running job, so the broker no longer starts its own orders on top of load it does not run, such as the jobs of the GitHub Actions runner on the same machine (#292). The hooks `ACTIONS_RUNNER_HOOK_JOB_STARTED` and `ACTIONS_RUNNER_HOOK_JOB_COMPLETED` take and release it; `install-runner` writes them. A reservation lapses after `--ttl` (6 hours by default) if it is never released, is kept in `broker.db` (schema 8) and is shown on the pool line of `runners` and in the pool use of `status`.

**Changed:** `explain` and the capabilities probe name an intake refusal of a broker instead of reporting that the order fits (#295). When every broker refuses an order at intake, the hub rejects it with their code and figures.

**Fixed:** a broker that refused an order at intake stayed excluded for that order forever; it is now offered the order again after 300 s (#296).

**Changed:** the plugin is at 0.24.0.
