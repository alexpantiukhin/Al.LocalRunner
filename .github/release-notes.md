**Breaking:** the command group `localrunner reserve` is removed and replaced by slots (#305). A GitHub Actions self-hosted runner is registered as an unmanaged runner with `localrunner unmanaged add <name> --kind actions --dir <dir>`, which writes the job hooks and the two `.env` lines; the hooks call `localrunner slot acquire|release`, and a held slot holds the whole pool until it is released or its `--ttl` (6 hours by default) lapses. Run `unmanaged add` once for a runner that had the old hooks and restart that runner.

**Added:** `localrunner unmanaged add|remove` and `localrunner slot acquire|release` (#305). An unmanaged runner is listed by `runners`, `status` and `doctor` and in the Nodes tab. A waiting hook is the Actions step `Set up runner` and counts toward the job's `timeout-minutes`; `gh run cancel` does not stop it. One Actions runner runs one job at a time, and several Actions runners on one machine run one after another. The hook fails open (the job starts at once and the reason goes to the hook log); only an exhausted `--max-wait` fails the job. The broker database schema is 10.

**Changed:** `explain` and the capabilities probe name an intake refusal of a broker instead of reporting that the order fits (#295). When every broker refuses an order at intake, the hub rejects it with their code and figures.

**Fixed:** a broker that refused an order at intake stayed excluded for that order forever; it is now offered the order again after 300 s (#296).

**Changed:** the plugin is at 0.24.0.
