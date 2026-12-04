**Fixed:** an order the runner refused while it drained for an upgrade no longer stays stuck on the restarted runner: the refusal is replayed once and forgotten in one transaction, and a cancel of an order the runner received and never ran frees the broker (#303). Restored runners keep their environment and OS, so the dashboard keeps the split into machine and container runners (broker schema 9).

**Changed:** `upgrade` prints how each awaited job ended; a job still listed as running after its runner went keeps the hub and the broker up, nothing is replaced and the exit code is 1 (#303). `reload hub` connects brokers joined with `hub join` without a restart (#298). `history` and `status --recent` say where an order moved (#302). `cancel <job> --force` needs no `--as`, and `secret list` takes `--broker` (#299).

**Added:** `broker install-service --no-start` and `broker start-service` (#297). The dashboard cards of a runner and a job have comparable Description and Provided capabilities / Requested sections, one runner name everywhere and a short waiting cell in the grid (#304).

**Changed:** the plugin is at 0.25.0.
