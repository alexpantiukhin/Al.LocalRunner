**Added:** the dashboard has a **Nodes** tab: a map of machines (a machine is a broker) with their runners and zones. The broker of zone `local` is in the centre, the further the zone the further from it; each machine card shows its state, OS, free disk and the free share of its pool, and its runners stand in two columns, "on the machine" and "in a container", with a state dot, `working` or `idle` and capacity. Tiles above the map count runners, machines, free cores, memory and disk, working runners and waiting orders. A click opens a side card, `g n` opens the tab.

**Added:** a runner reports where it runs (`environment`: `host` or `container`) and the OS it runs on (`os`) in its capabilities. Both fields are optional: runners of an earlier version do not send them, and the broker passes them through without changing how orders are routed.

**Changed:** the `status-runner` skill, both READMEs and the architecture documents describe the Nodes tab.
