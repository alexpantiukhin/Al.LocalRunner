**Added:** `localrunner restart <runners> [--wait-timeout T]` drains the named runners, waits for their jobs and starts the same runners again.

**Changed:** `down --wait` no longer gives up while a runner drains its job: a limit applies only with `--wait-timeout`, and when it passes the command names the order that holds each runner. An order that waits for a runner in drain is shown as `draining`, not `offline`.

**Fixed:** an order the hub places again at the broker that returned it (`moved`) runs as a new run with its own result stream, and the hub closes an order as lost when the same `seq gap` repeats three times, instead of reconnecting forever (#203).

**Changed:** the `ci-docs` profile asks for the `cargo` tag, the skills and both READMEs describe the above.
