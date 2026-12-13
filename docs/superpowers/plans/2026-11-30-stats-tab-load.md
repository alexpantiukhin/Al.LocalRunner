# Stats tab: load of brokers and runners — implementation plan (#238)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the per-profile Stats tab of the dashboard with the load of brokers, runners and clients, asked for on demand, as in the agreed mockup.

**Architecture:** A new read of the broker (`ReadRequest::Load`) computes, from the stored job rows, mergeable distributions (`lr_core::Dist`) per runner and per client. The hub side (`lr-cli`) merges the answers of all brokers and sums them into a `LoadReport` (groups by broker, runner, client, with percentiles already computed). The dashboard serves it on its own route `/api/load` and the page asks for it only when the tab opens, on Refresh and when a control changes; the snapshot no longer carries statistics. No schema change.

**Tech Stack:** Rust workspace (`lr-core`, `lr-proto`, `lr-abstractions`, `lr-broker`, `lr-cli`, `lr-dashboard`), vanilla JS page tested in node (`crates/lr-dashboard/tests/page_*.rs`).

**Spec:** GitHub issue #238 (body kept in `temp/issue-stats-tab.md`); mockup `temp/mockup/stats-tab.html` (fake data, every control works).

## Global Constraints

- Respond to the user in Russian; code, commits, issues, PR text are English. No agent attribution in commits or PRs (no `Co-Authored-By`, no "Generated with").
- No comments in code except doc comments on public items. Do not create files unless needed; read a file before changing it; scratch files in `temp/`.
- Generic core: the broker, hub and page never name a consumer, language or toolchain; profiles are not a grouping or a filter anywhere in this feature.
- Tests do not wait on real time: use the manual clock of the broker tests; no `sleep` or polling for a result.
- Every `cargo build/check/test/clippy/doc` runs through `localrunner` profiles, never by hand, subagents included. Commit and push the branch before every submission, pass `--arg ref=<branch>`, never restrict the zone. Submit detached and wait with a Monitor: `localrunner submit rust-test --as <label> --arg ref=<branch> --arg pkg=<crate> --arg filter=<test> --detach`, then `localrunner wait <id>`. Full set (`rust-fmt`, `rust-clippy`, `rust-unit`, `ci-docs`) once before the PR; the PR only after the user accepted the result on a temporary `--state-dir`.
- A change of behavior changes `plugin/` and the docs in the same PR; `README.md`/`README.ru.md` and `docs/architecture.html`/`docs/architecture.en.html` change in pairs.
- Every new wire field is optional (`#[serde(default, skip_serializing_if = ...)]`); a new request is answered by an older broker with `ReadReply::Unknown` and must not break the page.
- Period: `[since, now]`, default 24 h; the page offers 1 h, 24 h, 7 d and a custom number of hours; the server accepts 60 s to 366 days.
- Evenness is measured by busy time. Waiting belongs to the hub: wait is carried by the "all orders" and per-client rows only, never by a runner or broker row.
- Work in a worktree on branch `feat/238-stats-load` (superpowers:using-git-worktrees), made from `main` (#234 is merged; plugin `version` on `main` is `0.19.0`).

## Review Focus

- A broker that does not know `Load` (reply `Unknown`) is named in the page note and the other brokers still show. Pinned in Tasks 4, 6.
- A run with an unreadable or missing stored spec is counted in runs and busy time, and left out of the requested-resource figures. Pinned in Task 3.
- Orders that never started (rejected at intake, cancelled while waiting) count nowhere: not in runs, wait, run time or busy time. Pinned in Task 3.
- A run that started before the period and still ran inside it adds only the part inside to busy time and is not a run of the period. Pinned in Task 3.
- A runner that was removed but has runs in the period is listed with zero capacity and no fill, not dropped and not divided by zero. Pinned in Tasks 3, 4.
- More runs in the period than the scan reads: the answer says `truncated` and the page says the oldest runs are left out. Pinned in Tasks 3, 6.
- A client that is not the broker owner sees only its own runs. Pinned in Task 3.
- Nothing refreshes by itself: a snapshot refresh or an SSE update never asks `/api/load` or redraws the tab. Pinned in Task 6.
- The saved snapshot file (`/snapshot.html`, no server) opens the tab without an error and says the statistics are in the live dashboard. Pinned in Task 6.

---

### Task 1: Mergeable distribution `Dist`

**Files:**
- Create: `crates/lr-core/src/dist.rs`
- Modify: `crates/lr-core/src/lib.rs` (`pub mod dist; pub use dist::{Dist, Summary};`)
- Test: `crates/lr-core/tests/dist.rs`

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)] pub struct Dist` (count, sum, min, max and sparse `buckets: Vec<(u16, u64)>`, all private).
  - `impl Dist { pub fn record(&mut self, v: u64); pub fn merge(&mut self, other: &Dist); pub fn is_empty(&self) -> bool; pub fn summary(&self) -> Option<Summary>; }`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub struct Summary { pub count: u64, pub min: u64, pub avg: u64, pub median: u64, pub p95: u64, pub max: u64 }`

Bucket scheme (fixed, the same on every peer): 200 buckets, upper bound `b[0] = 0`, `b[i] = max(b[i-1] + 1, ceil(b[i-1] * 1.2))`; a value goes to the first bucket whose bound is at least the value, a value above the last bound goes to the last bucket. A percentile is the nearest rank `ceil(pct * count / 100)` walked over the buckets, answered as the bucket bound, clamped to `[min, max]`; `avg = sum / count` rounded down; `sum` saturates.

- [ ] **Step 1: Write the failing tests** in `dist.rs` tests:
  - `values_up_to_five_are_exact`: record 1..=5; `summary()` has median 3, p95 5, min 1, max 5, avg 3.
  - `p95_stays_within_a_fifth_above_the_true_value`: record `i * 1000` for i in 1..=1000; `950_000 <= p95 <= 1_140_000`.
  - `merging_equals_recording_everything_in_one`: two dists of disjoint halves of 1..=500; `a.merge(&b) == one`.
  - `an_empty_dist_has_no_summary`; `merging_an_empty_dist_changes_nothing`.
  - `u64_max_does_not_overflow`: record `u64::MAX` twice; summary has `max == u64::MAX`, no panic.
  - `a_dist_survives_json`: `serde_json` round trip equals the original; a `Dist::default()` serializes without a `buckets` entry.
- [ ] **Step 2: Run** `rust-test --arg pkg=lr-core --arg filter=dist`; expect compile error.
- [ ] **Step 3: Implement** `dist.rs` per the scheme above (bounds table built once with `std::sync::OnceLock`); `#[serde(default, skip_serializing_if = "Vec::is_empty")]` on `buckets`.
- [ ] **Step 4: Run again; expect PASS.**
- [ ] **Step 5: Commit** `feat(core): a mergeable distribution with median and p95`.

### Task 2: Wire types and the `Load` request

**Files:**
- Create: `crates/lr-proto/src/load_view.rs`
- Modify: `crates/lr-proto/src/lib.rs` (export), `crates/lr-proto/src/api.rs` (`ReadRequest::Load(LoadFilter)` next to `Stats`; `ReadReply::Load(LoadView)`)
- Test: `crates/lr-proto/tests/compat_reads.rs` (add), `crates/lr-proto/tests/messages.rs` (round trip, if it lists every request)

**Interfaces:**
- Consumes: `lr_core::{Dist, Timestamp}`.
- Produces (all `Debug, Clone, PartialEq, Eq, Serialize, Deserialize`, `Default` where listed):
  - `LoadFilter { client: Option<String>, runner: Option<String>, since: Option<Timestamp> }` (`Default`).
  - `RunLoad { runs: u64, lost: u64, busy_ms: u64, mem_mb_ms: u64, cpu_ms: u64, wait_ms: Dist, run_ms: Dist, req_mem_mb: Dist, req_cpu: Dist, req_timeout_s: Dist, peak_mem_mb: Dist, peak_vs_req_pct: Dist }` (`Default`).
  - `RunnerLoad { runner: String, mem_mb: u64, cpu: u32, load: RunLoad }`; `ClientLoad { client: String, label: String, load: RunLoad }`.
  - `LoadView { now: Timestamp, since: Timestamp, truncated: bool, all: RunLoad, runners: Vec<RunnerLoad>, clients: Vec<ClientLoad> }`.

- [ ] **Step 1: Write the failing tests**:
  - `load_request_from_an_older_sender_without_filters_parses`: `{"type":"load"}` parses to `ReadRequest::Load(LoadFilter::default())`; a default filter serializes without `client`, `runner`, `since` keys.
  - `an_older_broker_answers_a_load_request_with_unknown`: reply JSON `{"type":"unknown"}` parses to `ReadReply::Unknown` (the existing rule; assert it for this request).
  - `a_load_view_without_the_fields_of_a_newer_minor_parses`: a `LoadView` JSON with an extra key parses; one without `truncated` parses with `false`.
- [ ] **Step 2: Run** `rust-test --arg pkg=lr-proto --arg filter=load`; expect FAIL.
- [ ] **Step 3: Implement** the types above, `#[serde(default)]` on every field except the identifying ones, doc comments on every public item; wire them into `ReadRequest` and `ReadReply`; `rg -n "ReadRequest::Stats" crates` and add the arm wherever a `match` over every request is exhaustive (the hub forwards unknown-to-it requests; check `crates/lr-hub/src/cli.rs` compiles).
- [ ] **Step 4: Run `rust-test` for `lr-proto` and `lr-hub`; expect PASS.**
- [ ] **Step 5: Commit** `feat(proto): the Load read`.

### Task 3: The broker computes the load

**Files:**
- Create: `crates/lr-broker/src/load.rs` (pure), `crates/lr-broker/src/engine/load.rs` (handler)
- Modify: `crates/lr-broker/src/lib.rs` (`pub mod load;`), `crates/lr-broker/src/engine/mod.rs` (`mod load;`), `crates/lr-broker/src/engine/read.rs` (arm `ReadRequest::Load(f) => self.load(&viewer, f).await`)
- Test: `crates/lr-broker/tests/load.rs` (new; build `JobRecord` fixtures as `tests/read_api.rs` and `tests/retention.rs` do, with the fake store), `crates/lr-broker/tests/read_api.rs` (add the handler test)

**Interfaces:**
- Consumes: `lr_abstractions::{JobRecord, JobFilter}`, `lr_proto::{LoadFilter, LoadView, RunLoad, RunnerLoad, ClientLoad}`, `SCAN_LIMIT` of `engine/read.rs`.
- Produces: `pub fn compute_load(jobs: &[JobRecord], filter: &LoadFilter, now: Timestamp, capacity: &BTreeMap<String, (u64, u32)>, truncated: bool) -> LoadView`; `Engine::load(&self, viewer: &Viewer, f: LoadFilter) -> ReadReply`.

Definitions the tests pin (`since` is `filter.since`, default `now - 24 h`):
- The handler reads `JobFilter { client, runner, ran_since: Some(since), limit: Some(SCAN_LIMIT), ..default }`; a viewer that is not the owner gets `client = Some(viewer.key)` as `stats` does; `capacity` is `(caps.mem_mb, caps.cpu)` per runner of `self.runners`; `truncated = jobs.len() == SCAN_LIMIT`.
- A run is **of the period** when `started_at >= since`. Only runs of the period count in `runs`, `lost` (state `Lost`), and the distributions. `wait_ms = started_at - queued_at` is recorded in `all` and in the client row, never in a runner row. `run_ms = finished_at - started_at` for finished runs.
- Busy: for every selected run, the overlap of `[started_at, finished_at.unwrap_or(now)]` with `[since, now]` goes to `busy_ms`; `mem_mb_ms` and `cpu_ms` are the requested memory and CPU times that overlap. A run without `started_at` counts nowhere.
- Requested figures come from `spec.resolved_json` at `["requirements"]` keys `mem_mb`, `cpu`, `timeout_s`; an unreadable or missing one is left out of those distributions and adds 0 to `mem_mb_ms`/`cpu_ms`. `peak_vs_req_pct = peak_mem_mb * 100 / req_mem_mb` when both exist and the request is above 0.
- Runner rows: every runner of `capacity` (also with no runs) and every runner named by a selected run (capacity `(0, 0)` when not in `capacity`). Client rows by client key with the label of the run. `all` is the sum over every selected run.

- [ ] **Step 1: Write the failing tests** (`load.rs`), each with a fixture of 2 to 4 runs:
  - `busy_time_is_the_overlap_of_a_run_with_the_period` (a run that started 30 min before `since` and ended 10 min after: busy 10 min, `runs == 0`).
  - `a_run_that_never_started_counts_nowhere` (a cancelled waiting run and a `rejected_no_matching_runner` one).
  - `wait_is_in_all_and_in_the_client_row_and_never_in_a_runner_row`.
  - `requested_resources_come_from_the_stored_requirements_and_an_unreadable_spec_is_skipped`.
  - `mem_and_cpu_time_are_the_request_times_the_overlap`; `peak_against_request_is_a_percent_of_the_request`.
  - `a_runner_without_runs_is_listed_and_a_removed_runner_has_zero_capacity`.
  - `a_client_that_is_not_the_owner_sees_only_its_own_runs`; `the_scan_limit_marks_the_answer_truncated`.
  - In `read_api.rs`: `load_is_answered_with_the_clock_of_the_broker` (manual clock; the reply is `ReadReply::Load` with `now` equal to the clock).
- [ ] **Step 2: Run** `rust-test --arg pkg=lr-broker --arg filter=load`; expect FAIL.
- [ ] **Step 3: Implement** `compute_load` and the handler per the definitions; one pass over `jobs` building the three maps.
- [ ] **Step 4: Run `rust-test` `lr-broker`; expect PASS.**
- [ ] **Step 5: Commit** `feat(broker): the Load read computes busy time, wait, run time and requested resources`.

### Task 4: The hub side merges the brokers into a report

**Files:**
- Create: `crates/lr-proto/src/load_report.rs`, `crates/lr-cli/src/load_model.rs`
- Modify: `crates/lr-proto/src/lib.rs`, `crates/lr-cli/src/lib.rs` (or `main.rs` module list, as `dashboard_model` is declared)
- Test: `crates/lr-proto/tests/load_report.rs`, `crates/lr-cli/tests/load_model.rs` (a fake IPC broker as `tests/dashboard_source.rs` builds)

**Interfaces:**
- Consumes: `LoadView`, `lr_core::Summary`, `read(client, broker, request)` and `known_brokers` from `crates/lr-cli/src/commands/view.rs`.
- Produces (`load_report.rs`, `Serialize, Deserialize`):
  - `GroupReport { name: String, broker: Option<String>, runners: u64, mem_mb: u64, cpu: u32, runs: u64, lost: u64, busy_ms: u64, mem_fill_bp: Option<u32>, cpu_fill_bp: Option<u32>, wait_ms: Option<Summary>, run_ms: Option<Summary>, req_mem_mb: Option<Summary>, req_cpu: Option<Summary>, req_timeout_s: Option<Summary>, peak_mem_mb: Option<Summary>, peak_vs_req_pct: Option<Summary> }`
  - `LoadReport { taken_at: Timestamp, since: Timestamp, truncated: bool, brokers: Vec<GroupReport>, runners: Vec<GroupReport>, clients: Vec<GroupReport>, wait_ms: Option<Summary>, without_load: Vec<String> }`
- Produces (`load_model.rs`): `pub fn load_report(per_broker: Vec<(String, LoadView)>, without_load: Vec<String>, taken_at: Timestamp) -> LoadReport`; `pub async fn build_load(client: &IpcClient, query: &LoadQuery) -> Result<LoadReport, String>` (`LoadQuery` from Task 5; define it here as `lr_abstractions::LoadQuery` first if Task 5 is not done).

Rules: a broker group is the merge of the runner rows of that broker; `brokers` and `runners` rows have `wait_ms: None`; client rows (merged across brokers by client key) and the top `wait_ms` carry wait. `mem_fill_bp = mem_mb_ms * 10000 / (mem_mb * period_ms)` with `period_ms = now - since`, `None` when the capacity or the period is 0 (a removed runner), not capped. `truncated` is true if any broker is. A broker whose reply is `Unknown` or an error goes to `without_load`.

- [ ] **Step 1: Write the failing tests**:
  - `load_model: two_brokers_merge_into_group_rows_and_one_hub_wait` (the p95 of the merged wait lies between the p95 of each broker and is computed from merged buckets).
  - `load_model: runner_and_broker_rows_have_no_wait`.
  - `load_model: fill_is_requested_time_over_capacity_time_and_is_none_for_a_removed_runner`.
  - `load_model: an_older_broker_goes_to_without_load_and_the_rest_still_show`.
  - `load_model: the_broker_filter_asks_only_that_broker_and_the_client_and_runner_filters_go_to_the_broker`.
  - `load_report: a_report_without_without_load_or_truncated_parses` (older/newer shapes).
- [ ] **Step 2: Run** `rust-test --arg pkg=lr-cli --arg filter=load` and `--arg pkg=lr-proto --arg filter=load_report`; expect FAIL.
- [ ] **Step 3: Implement** both files per the rules; `build_load` asks every available broker (`known_brokers`) concurrently-or-in-order as `build_snapshot_page` does, with `ReadRequest::Load(LoadFilter { client, runner, since })` where `since = now - period_s`.
- [ ] **Step 4: Run both; expect PASS.**
- [ ] **Step 5: Commit** `feat(cli): the load report of all brokers`.

### Task 5: The route `/api/load`; statistics leave the snapshot

**Files:**
- Modify: `crates/lr-abstractions/src/datasource.rs` (`LoadQuery`, `DataSource::load` with a default), `crates/lr-abstractions/src/fakes/misc.rs:381` (`FakeDataSource::with_load(Value)`, follow its existing builder style), `crates/lr-dashboard/src/server.rs` (route and handler), `crates/lr-cli/src/dashboard.rs` (`HubSource::load`), `crates/lr-cli/src/dashboard_model.rs` (drop `merge_stats` and the `ReadRequest::Stats` call), `crates/lr-proto/src/dashboard.rs` (drop `DashboardSnapshot.stats`), fixtures that build the snapshot (`crates/lr-dashboard/tests/common/mod.rs:129`, `crates/lr-proto/tests/dashboard_model.rs:66`, `crates/lr-cli/tests/dashboard_source.rs:123,211,304`)
- Test: `crates/lr-dashboard/tests/routes.rs` (add), `crates/lr-cli/tests/dashboard_source.rs` (adjust and add)

**Interfaces:**
- Consumes: `build_load`, `LoadReport` (Task 4).
- Produces: `pub struct LoadQuery { pub period_s: u64, pub broker: Option<String>, pub runner: Option<String>, pub client: Option<String> }`; `DataSource::load(&self, query: LoadQuery) -> Result<serde_json::Value, DataError>` (default: `Err(DataError::Unavailable("statistics are not served by this source".into()))`, so the existing sources compile); route `GET /api/load?period=<seconds>&broker=&runner=&client=` answering the JSON of `LoadReport`.

- [ ] **Step 1: Write the failing tests**:
  - `routes: load_returns_the_json_of_the_source_for_the_asked_period` (the source records the `LoadQuery` it got; `period=3600` becomes `period_s == 3600`, empty `broker=` becomes `None`).
  - `routes: load_with_a_period_under_60_s_or_over_366_days_or_not_a_number_is_400`.
  - `routes: load_needs_the_session_cookie_like_the_other_api_routes`.
  - `routes: a_source_that_cannot_serve_load_answers_503_with_its_text`.
  - `dashboard_source: the_snapshot_asks_no_stats_of_any_broker` (the fake broker panics on `ReadRequest::Stats`; the snapshot builds).
  - `dashboard_source: hub_source_load_returns_a_report_with_each_broker_in_a_group`.
- [ ] **Step 2: Run** `rust-test` for `lr-dashboard` (filter `load`) and `lr-cli` (filter `dashboard_source`); expect FAIL.
- [ ] **Step 3: Implement** the trait method, the handler (reuse the cookie and error mapping of `log`; parse with `Query<LoadParams>`), `HubSource::load` (open the hub client, `build_load`, serialize), and delete `stats` from the snapshot and its fixtures; `rg -n "\.stats\b|stats:" crates/lr-dashboard crates/lr-proto crates/lr-cli --glob "!**/stats_view.rs"` shows what is left. The CLI command `stats` and `StatsView` stay untouched.
- [ ] **Step 4: Run `rust-test` for `lr-abstractions`, `lr-proto`, `lr-dashboard`, `lr-cli`; expect PASS.**
- [ ] **Step 5: Commit** `feat(dashboard): /api/load; the snapshot carries no statistics`.

### Task 6: The Stats tab of the page

**Files:**
- Create: `crates/lr-dashboard/src/page_load.js` (global `LRLoad`: `LRLoad.render(root, report, ask)` builds the blocks; the controls, the asking and the state live in `page.js`)
- Modify: `crates/lr-dashboard/src/snapshot.rs:11-12` (bundle `page_load.js` after `page_charts.js`), `crates/lr-dashboard/src/page.js` (remove `renderStats`; `S.load`, `askLoad()`, hash and `localStorage` keys, tab handlers, `g s`, the export rows of the Stats tab), `crates/lr-dashboard/src/page.html` (controls inside `#tab-stats`), `crates/lr-dashboard/src/page_charts.js` (remove `saturation` and `lanes`, keep `bars` and `meter`), `crates/lr-dashboard/src/page.css` if needed, `crates/lr-dashboard/tests/page_dom.js` (`fetch` records every URL in `urls` and answers `/api/load` from `loadData`)
- Test: `crates/lr-dashboard/tests/page_load.rs` (new, built like `page_behaviour.rs`); delete `stats_show_saturation_by_wait_reason_and_runner_lanes_of_the_day` in `page_logic.rs`

**Interfaces:**
- Consumes: the JSON of `LoadReport` (Task 4) from `/api/load`.
- Produces: the tab as in the mockup. Controls and ids: `ld-group` (broker | runner | client), `ld-metric` (busy | runs | fill), `ld-period` (3600 | 86400 | 604800 | custom) with `ld-hours`, filters `ld-broker`, `ld-runner`, `ld-client`, block toggles `ld-show-hub`, `ld-show-jobs`, `ld-show-why`, `ld-show-lost`, button `ld-refresh`, stamp `ld-stamp` ("as of HH:MM:SS"). Blocks: load by group (busy time bars with the share of all busy time; fill bars for memory and CPU for brokers only), "Hub: waiting in the queue" (min, avg, median, p95, max for all orders and per client), "Jobs and resources" (a table per group row: run time, requested memory, CPU and timeout, measured peak memory, peak against request), lost runs per runner. The "why the skew" toggle is added in Task 8.
- Notes (exact texts): static snapshot: `Statistics are shown by the live dashboard.`; `without_load`: `No statistics from: <names>.`; `truncated`: `The broker holds more runs than were counted; the oldest are left out.`
- State: group, metric, period, hours, filters and toggles are kept in the address hash (`ld_group`, `ld_metric`, `ld_period`, `ld_hours`, `ld_broker`, `ld_runner`, `ld_client`) and in `localStorage` key `lr.load`; the global filter `f-profile` has no effect on this tab.

- [ ] **Step 1: Write the failing tests** (`page_load.rs`; `page: ` prefix as the neighbours use):
  - `opening_the_stats_tab_asks_for_the_load_once_and_a_snapshot_refresh_does_not_ask_again` (count `urls` that start with `/api/load` after open, after an SSE `update` and the `refresh`).
  - `refresh_asks_again_and_changing_a_control_asks_again`; `the_ask_carries_period_and_filters` (`/api/load?period=3600&broker=vps`).
  - `grouping_by_runner_or_client_redraws_without_a_new_ask`.
  - `the_fill_metric_is_available_for_brokers_only_and_a_switch_away_resets_it_to_busy`.
  - `wait_is_in_the_hub_block_and_in_no_group_row`.
  - `a_broker_without_load_is_named_in_a_note`; `a_truncated_report_shows_its_note`.
  - `a_static_snapshot_says_statistics_are_live_only_and_asks_nothing` (`config.live == false`).
  - `the_choice_is_kept_in_the_address_and_restored`; `there_is_no_profile_on_the_tab` (the text of `#tab-stats` has no "profile" in any case).
  - `an_error_from_the_route_shows_its_text_and_keeps_the_last_report`.
- [ ] **Step 2: Run** `rust-test --arg pkg=lr-dashboard --arg filter=page_load`; expect FAIL.
- [ ] **Step 3: Implement** the JS and markup; `render()` redraws the tab from `S.load` only and never fetches; `askLoad()` is called by the tab handlers (`click` on the tab, `g s`, restore with `tab=stats`), `ld-refresh` and the control `change` handlers; a late answer of an older ask is dropped (compare an ask counter).
- [ ] **Step 4: Run `rust-test` for `lr-dashboard` (all page tests); expect PASS.** Open the page on a temporary state dir and compare it with `temp/mockup/stats-tab.html`.
- [ ] **Step 5: Commit** `feat(dashboard): the Stats tab shows the load of brokers and runners on demand`.

### Task 7: Docs and plugin

**Files:**
- Modify: `docs/architecture.en.html` (the dashboard "Statistics" bullet near line 882) and `docs/architecture.html` (near line 883): describe the new tab (controls, blocks, on demand, hub wait, fill for brokers, not per profile); leave the CLI `stats` bullets (line 852 / 853) as they are. `plugin/skills/status-runner/SKILL.md:22` (add the Stats tab, key `g s`, on demand with Refresh, what each block answers). `plugin/.claude-plugin/plugin.json` and `plugin/.codex-plugin/plugin.json` (same new `version`, above `0.19.0`; the number is agreed with the user, not guessed: the implementer does not raise it, the controller asks before the pull request).
- Test: `ci-docs` and `skills-lint` profiles.

- [ ] **Step 1: Edit** the files above; `rg -n -i "stats tab|Statistics page|страница «Статистика»" README*.md docs plugin` shows anything else that names the old tab.
- [ ] **Step 2: Run** `ci-docs` and `skills-lint` (`--arg ref=<branch>`); expect PASS.
- [ ] **Step 3: Commit** `docs: the Stats tab of the dashboard`.
- [ ] **Step 4:** write the answers to the five plugin-audit questions of `AGENTS.md` into the PR description (what was checked in `plugin/`, and the check that the skill's quoted texts match the page).

### Task 8: "Why the skew" (#234 is merged; `fit_list` exists in `crates/lr-broker/src/engine/fits.rs`)

**Files:** Modify `crates/lr-proto/src/load_view.rs` (`RunnerLoad.fits: FitCount`, `#[serde(default)]`), `crates/lr-broker/src/load.rs` and `engine/load.rs`, `crates/lr-proto/src/load_report.rs` (`GroupReport.only_here: Option<u64>`, `any: Option<u64>`), `crates/lr-cli/src/load_model.rs`, `page_load.js`; tests next to each.

**Interfaces:**
- Consumes (confirm the exact names against the merged #234): `Engine::fit_list(&self, viewer, client, req: &Requirements) -> Vec<RunnerFit>` with `RunnerFit { runner, fits, reasons, state }`.
- Produces: `FitCount { only_here: u64, any: u64 }` per runner: over the runs of the period with readable requirements, `only_here` counts runs for which this runner is the only one that fits, `any` the runs for which more than one fits; the text on the page says the verdict is computed against the runners as they are now.

- [ ] **Step 1: Write the failing tests:** `load: a_run_that_fits_one_runner_counts_for_only_here_of_that_runner`, `load: a_run_that_fits_two_runners_counts_as_any_for_both`, `load: a_run_with_an_unreadable_spec_counts_for_neither`, `page: the_why_block_shows_only_here_and_any_and_the_as_of_now_note`, `page: an_older_broker_without_fits_hides_the_why_block`.
- [ ] **Step 2: Run; expect FAIL.** **Step 3: Implement.** **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat(dashboard): why the load is skewed: orders that fit only one runner`.

### Task 9: Rejected orders (confirmed by the user 2026-12-01: broker-side rejections only; the block says that hub-side refusals are not counted)

The broker stores a refusal at intake as a run with state `cancelled`, no `started_at` and `cancel_reason` `rejected_<name>: <text>` (`record_rejected` in `crates/lr-broker/src/engine/orders.rs`); `history --result rejected` lists them. Refusals made by the hub itself (outbox expired, zone not served, brokers unreachable, local user unknown) are kept only in memory and are not in the broker's rows. #238 listed "rejected orders" under "Not now" on the belief that nothing is stored; that is true only for the hub's own refusals. The user confirmed it on 2026-12-01.

**Files:** Modify `load_view.rs` (`LoadView.rejected: Vec<RejectedCount>`, `RejectedCount { code: String, orders: u64, example: String, clients: Vec<String> }`), `crates/lr-broker/src/load.rs`, `load_report.rs`, `load_model.rs`, `page_load.js` (block "Rejected orders", toggle `ld-show-rejected`); tests next to each.

- [ ] **Step 1: Write the failing tests:** `load: rejected_orders_are_counted_by_reason_with_one_example_and_their_clients`, `load: a_rejected_order_is_in_no_other_figure` (already pinned in Task 3; repeat the assertion on `rejected`), `page: the_rejected_block_lists_reasons_and_says_the_hub_own_refusals_are_not_here`.
- [ ] **Step 2: Run; expect FAIL.** **Step 3: Implement** (the period selects by `queued_at >= since` for these rows; the example is the text after `: ` of the first). **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat(dashboard): rejected orders on the Stats tab`.

---

## Self-review

- **Spec coverage:** controls and persistence (Task 6); load by group and share of busy time (Tasks 3, 4, 6); fill for brokers only (Tasks 4, 6); hub wait (Tasks 3, 4, 6); jobs and resources (Tasks 3, 4, 6); lost runs (Tasks 3, 6); "why the skew" (Task 8); on demand and Refresh (Tasks 5, 6); an older broker (Tasks 2, 4, 6); mergeable percentiles (Tasks 1, 4); docs and plugin (Task 7). Not planned, as the issue says: profiles, live update, queue now, lanes, reasons of waiting over time, offline time, peak CPU. Not in the issue but now found possible without new data: rejected orders (Task 9, confirmed).
- **Types:** `LoadFilter`, `RunLoad`, `LoadView` (Task 2) are the ones Tasks 3 and 4 use; `LoadQuery` is defined in Task 5 and used by Task 4's `build_load` (Task 4 says to define it first if needed); `GroupReport`/`LoadReport` (Task 4) are what the page of Task 6 reads.
- **Proportion:** the plan is shorter than the code it describes; bodies are not written, only signatures, rules and tests.
