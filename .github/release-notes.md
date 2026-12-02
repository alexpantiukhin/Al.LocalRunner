**Changed:** the Stats tab of the dashboard shows the load of brokers, runners and clients instead of statistics per profile. Group by broker (a row expands into its runners), runner or client; metric busy time, runs or resource fill (memory and CPU, brokers only); period 1 hour, 24 hours, 7 days or custom; filters broker, runner and client. Blocks: load by group, hub wait, jobs and resources, why the skew (which orders fit only one runner), lost runs and the orders a broker refused at intake. The tab is computed on demand from the stored jobs and asks only when it opens, on Refresh and when a control changes; a broker too old to answer is named in a note. The CLI `stats` is unchanged.

**Added:** the broker answers a new read for these statistics (`GET /api/load` on the dashboard); percentiles of several brokers are merged from histograms.

**Fixed:** the common filter bar is hidden on the Stats tab, where it filtered nothing.

**Changed:** the plugin is at 0.20.0.
