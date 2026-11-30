**Added:** the runner card shows everything the broker matches on, the same in `localrunner runners <name>` and in the Nodes graph of the dashboard: capacity and free resources, tags, programs found and not found (with a note that only declared programs are listed), services with their state, the timeout ceiling, `min_mem_mb` and `min_free_disk_mb`, commands, secrets (source and whether they give a value, never a value) and `job_env` names.

**Added:** the job card lists what the order needs from a runner (memory, CPU, disk, timeout, programs, tags and exclusive tags, services, caches, commands, allowed zones, arguments) and has a Runners tab: for every runner, fits or does not fit, and why. Cards link to each other and have a back arrow. `localrunner profile check` judges a profile against the runners of every broker the hub knows, with the same wording.

**Added:** an order waits at most an hour for runners that are all offline; then the broker gives it back with `rejected_runner_offline`, and the hub moves it to another broker or refuses it. `localrunner wait` prints `moved:` or `returned:` instead of `finished: cancelled` for such an order.

**Added:** a runner offline for more than 7 days is left out of `runners`, `status` and the dashboard and counted instead; `runners --all` and a checkbox on the dashboard show it. The Nodes graph shows tags and the queue.

**Added:** `upgrade` starts the OS services of the runners again after the binary is replaced, and `runner remove` accepts the `local:` prefix.

**Changed:** the Runners and Brokers tabs of the dashboard are gone, the Nodes graph replaces them. The `branch` field of an order is removed (`--arg ref=` replaces it); the broker database moves to schema 7. An error in one profile breaks only that profile. The plugin is at 0.18.0.

**Fixed:** a stored runner keeps `min_free_disk_mb` across a restart of the broker.
