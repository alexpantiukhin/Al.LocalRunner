**Added:** `[grace] start_s` (default 120 s): an order assigned to a runner that never starts it goes back to the queue; `explain` names the runner state (drain) and the time left. `upgrade` updates the broker OS service at its end after one rights prompt (`--yes` agrees, also without a terminal; `--no-elevate` leaves the line to you). Without `--compose`, `upgrade` prints the ready `upgrade --compose FILE` command for the compose files of running localrunner containers.

**Changed:** the secrets of a restarted runner are checked after the restart by what the runner reports (the warning before the restart is gone). `upgrade` does not print the dashboard link again; a dashboard page that cannot reconnect for a minute says to run `localrunner dashboard` for a new link.

**Fixed:** `upgrade` without a terminal hung on a node with runner OS services: the step that starts them took the standard-input lock twice (#285, #281); the step now ends within 5 minutes and names the command to run by hand. A runner that refused an order while draining recorded it as received, so the broker's second assignment was dropped and the order stayed assigned forever (#286).

**Changed:** the plugin is at 0.23.0.
