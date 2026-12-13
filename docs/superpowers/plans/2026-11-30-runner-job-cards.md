# Runner card, job card, runner verdicts: implementation plan (#234)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One runner card in the CLI and in the graph of the dashboard, a job card that shows what the job needs, a Runners tab in the job card (fits / does not fit and why), `profile check` against the runners, and no `branch` field.

**Architecture:** The rows of a card are built once in Rust (`CardRow`) and shipped to the dashboard in its model; the CLI prints the same rows. The verdict of a runner is one function of the broker (`Engine::fit_list`) over `lr_core::routing::suitable`, used by `explain`, by the dashboard route and by `profile check`. New wire fields are optional.

**Tech Stack:** Rust workspace (`lr-proto`, `lr-core`, `lr-broker`, `lr-hub`, `lr-store`, `lr-cli`, `lr-dashboard`), SQLite schema migrations, vanilla JS page tested in node (`crates/lr-dashboard/tests/page_*.rs`).

**Spec:** GitHub issue #234 (body kept in `temp/issue-runner-info.md`); mockup `temp/mockup.html` (served from `temp/`; `temp/page_graph.js` is a copy of the real graph code).

## Global Constraints

- Respond to the user in Russian; code, commits, issues, PR text are English. No agent attribution in commits or PRs (no `Co-Authored-By`, no "Generated with").
- No comments in code except doc comments on public items. Do not create files unless needed; read a file before changing it; save scratch files in `temp/`.
- Generic core: daemon, queue and scheduler never name a consumer, language or toolchain.
- Tests do not wait on real time: synchronize on an event; a timeout is only an upper bound.
- Every `cargo build/check/test/clippy/doc` runs through `localrunner` profiles (`.localrunner/profiles.toml`), never by hand, subagents included. Commit and push the branch before every submission and pass `--arg ref=<branch>`; never restrict the zone. Submit detached and wait: `localrunner submit <profile> --as <label> --arg ref=<branch> --detach`, then `localrunner wait`; start a Monitor for every wait. In progress use `rust-test` with `--arg pkg=<crate>` and `--arg filter=<test name>`; the full set runs once before the PR.
- A PR is created only after the local twins of its CI jobs are green on the final commit (`rust-fmt`, `rust-clippy`, `rust-unit`, `ci-docs`) and the user has accepted the result on an isolated state (temporary `--state-dir`), not on the live service. Say in the PR which test profile was used.
- A change of behavior changes `plugin/` and the docs in the same PR; README and architecture exist in pairs (`README.md` / `README.ru.md`, `docs/architecture.html` / `docs/architecture.en.html`) and change together.
- Every new wire field is optional (`#[serde(default, skip_serializing_if = ...)]`): an older broker, hub or runner must not break a newer reader and the reverse.
- Labels of rows that come from `runner.toml` are the config keys (`mem_mb`, `cpu`, `min_mem_mb`, `min_free_disk_mb`, `max_job_timeout_s`); resources are shown in MB with GB in brackets; values are never masked by name; no secret value and no `job_env` value is ever sent or shown (names only).
- Work in a worktree on branch `feat/234-runner-job-cards` (superpowers:using-git-worktrees).

## Review Focus

- Older peers: a broker without `fits` / `needs` / `runner_cards`, or a message that still carries `branch`, does not break the dashboard or the CLI (the tab and the block are absent, no error). Pinned in Tasks 1, 5, 7.
- A reader without access to the fields of an order gets no `needs`, no `args`, no `fits`. Pinned in Tasks 6 and 7.
- A finished job whose stored order is missing or unreadable: no block, no tab, no error. Pinned in Task 7.
- A runner offline for hours is listed with its state and never judged "does not fit" for being offline; one offline for more than 7 days is left out. Pinned in Task 7.
- The verdict is computed on demand for one job, never for every job of a snapshot (a history of 100 jobs times many runners). Pinned in Task 8.

---

### Task 1: Remove `branch` from the wire, the core and the views

**Files:**
- Modify: `crates/lr-core/src/identity.rs` (both structs), `crates/lr-cli/src/facts.rs` (drop the `git rev-parse --abbrev-ref HEAD` call and the field), `crates/lr-proto/src/api.rs` (`JobSummary.branch`, `JobDetail.branch`), `crates/lr-proto/src/dashboard.rs` (doc), `crates/lr-broker/src/api.rs` (masking and three copies), `crates/lr-broker/src/engine/orders.rs:123`, `crates/lr-hub/src/{duplicate,logs,track,cli}.rs`, `crates/lr-cli/src/dashboard_model.rs` (`detail_of`), `crates/lr-cli/src/commands/{view,history_cmd}.rs`, `crates/lr-dashboard/src/page.js` (`fillCard` row and search text), `crates/lr-broker/src/policy/validate.rs` (the `others_orders` text), doc comments in `lr-abstractions/src/process.rs`, `lr-exec/src/log.rs`, `lr-obs/src/metrics.rs`.
- Test: existing tests that name `branch` are updated; new tests below in `crates/lr-proto/tests/compat_fields.rs` and `crates/lr-hub/tests/` (duplicate).

**Interfaces:**
- Produces: `JobSummary`, `JobDetail`, `Identity` (core) and `JobRow` callers without a `branch` member. `JobRow.branch` itself goes in Task 2.

- [ ] **Step 1: Write the failing tests**
  - `proto: a_summary_with_a_branch_from_an_older_peer_still_parses` (`compat_fields.rs`): JSON of a `JobSummary` with `"branch": "x"` deserializes to `Ok`; assert `serde_json::to_value(&summary)` has no `branch` key.
  - `hub: orders_from_one_directory_on_two_branches_without_ref_are_duplicates`: two `OrderSpec` with equal profile, label, cwd and args are `same_order`.
  - `hub: the_log_header_has_no_branch_line`: the header text of a job log contains no `=== branch`.
- [ ] **Step 2: Run them; expect compile errors or FAIL** (`localrunner submit rust-test ... --arg pkg=lr-proto --arg filter=branch`, same for `lr-hub`).
- [ ] **Step 3: Remove the field everywhere listed in Files**, then `rg -n -i "branch"` over `crates/`, `plugin/`, `README*.md`, `docs/` and fix what is left that means the git branch (ignore `condition.rs` and `transport.rs`: another meaning). `same_order` compares profile, label, cwd, args.
- [ ] **Step 4: Run `rust-test` for `lr-proto`, `lr-core`, `lr-broker`, `lr-hub`, `lr-cli`, `lr-dashboard`**; expect PASS.
- [ ] **Step 5: Commit** `refactor: drop the branch field of the submitter, ref of --arg replaces it`.

### Task 2: Store: drop the `job.branch` column

**Files:**
- Modify: `crates/lr-store/src/schema.rs` (`BROKER.version` 6 to 7, `migrations` gets `broker_v7`), `crates/lr-store/src/sql/broker.sql` (no `branch` in `job`), `crates/lr-store/src/job_read.rs:16,31`, `crates/lr-store/src/job_write.rs:73,85`, `crates/lr-abstractions/src/store/broker_rows.rs:59` (`JobRow.branch`), `crates/lr-abstractions/src/store_contract/fixtures.rs`.
- Test: `crates/lr-store/tests/schema.rs`.

**Interfaces:**
- Produces: `fn broker_v7(tx: &Transaction<'_>) -> rusqlite::Result<()>`.

- [ ] **Step 1: Write the failing test** `schema: a_version_6_file_is_migrated_to_7_without_the_branch_column_and_keeps_its_jobs` (follow the existing migration tests of the file at `schema.rs:523`): build a v6 file with one job with `branch = 'x'`, open it, assert `columns(&path)["job"]` lacks `branch`, the job row is still readable, `PRAGMA user_version` is 7, and a backup `.bak-6` exists.
- [ ] **Step 2: Run it; expect FAIL.**
- [ ] **Step 3: Implement `broker_v7`** with `ALTER TABLE job DROP COLUMN branch`; check that the bundled SQLite accepts it (3.35+); if it does not, rebuild the table in the migration the way the earlier migrations that rebuilt tables did. Keep the trigger `job_final_state_is_written_once` and the indexes (they must survive the migration: assert them in the test).
- [ ] **Step 4: Run `rust-test` for `lr-store` and `lr-abstractions`**; expect PASS.
- [ ] **Step 5: Commit** `feat(store): schema 7 drops job.branch`.

### Task 3: Persist both `[accept]` values across a restart of the broker

**Files:**
- Modify: `crates/lr-store/src/registry.rs` (reads `accept` at line ~50 and writes it at ~310: both keys of the JSON), `crates/lr-abstractions/src/store/broker_rows.rs` (the runner row at ~423 gets `accept_min_free_disk_mb: Option<u64>`), `crates/lr-broker/src/engine/recovery.rs:77-78`, `crates/lr-abstractions/src/store_contract/fixtures.rs`.
- Test: `crates/lr-store/tests/broker_rows.rs`, `crates/lr-broker/tests/` (recovery).

- [ ] **Step 1: Write the failing tests**
  - `store: a_runner_row_keeps_min_mem_mb_and_min_free_disk_mb`: write a row with `Some(8192)` and `Some(40960)`, read it back, assert both.
  - `broker: a_restored_runner_still_has_its_min_free_disk_mb`: register a runner with `accept_min_free_disk_mb: Some(40960)`, restart the engine from the store, assert the runner view's capabilities carry `Some(40960)`.
- [ ] **Step 2: Run; expect FAIL** (`None` after the restart).
- [ ] **Step 3: Store `{"min_mem_mb": ..., "min_free_disk_mb": ...}` in the existing `accept` JSON column (no schema change); read both; `recovery.rs` passes the stored value.** A file written by the old code (only `min_mem_mb`) must still read.
- [ ] **Step 4: Run; expect PASS.** Add `store: an_accept_json_with_only_min_mem_mb_reads_with_no_disk_floor`.
- [ ] **Step 5: Commit** `fix(broker): a stored runner keeps min_free_disk_mb`.

### Task 4: `CardRow` and the runner card rows

**Files:**
- Create: `crates/lr-proto/src/card_rows.rs` (`CardRow`, `CardTone`), `crates/lr-cli/src/runner_rows.rs`.
- Modify: `crates/lr-proto/src/lib.rs` (export), `crates/lr-cli/src/commands/read_cmd.rs:469` (`runner_card` prints the rows through `Card`), `crates/lr-cli/src/lib.rs`.
- Test: `crates/lr-cli/tests/runner_rows.rs`.

**Interfaces:**
- Produces: `pub enum CardTone { Plain, Ok, Warn, Bad, Dim }` (serde snake_case); `pub struct CardRow { pub label: String, pub value: String, #[serde(default)] pub tone: CardTone }`; `pub fn runner_rows(r: &RunnerInfo, jobs: &[RunnerJob]) -> Vec<CardRow>`; `pub struct RunnerJob { pub job: JobId, pub state: String, pub profile: String }` (`jobs` is empty until Task 8 feeds it).

- [ ] **Step 1: Write the failing tests** (build a `RunnerInfo` fixture with every field set):
  - `rows_use_the_config_keys_as_labels`: labels include `mem_mb`, `cpu`, `max_job_timeout_s`, `min_mem_mb`, `min_free_disk_mb`, `commands`, `secrets`, `job_env`; none is `memory`.
  - `memory_is_in_mb_with_gb_in_brackets`: `mem_mb` row value is `"32768 (32 GB), free in the pool 19456"`; `disk` value is `"184320 MB free (180 GB)"`.
  - `min_rows_appear_only_when_set`: with `accept_*: None` neither label is present; with `Some` each has its own row and `min_free_disk_mb` shows the current free disk.
  - `programs_row_says_only_declared_programs_are_listed` and `not_found_programs_are_a_warn_row`.
  - `services_show_name_and_state_word`: `"postgres: unavailable"` with tone `Warn`.
  - `secrets_and_job_env_show_names_never_values`: `secrets` value `"NPM_TOKEN: env, not set"`; `job_env` lists names only.
  - `unmet_row_keeps_the_low_disk_reason`.
  - `cli_card_prints_the_same_labels_as_the_rows`: the labels of `runner_card` lines equal the labels of `runner_rows` (the label-equality test of the spec).
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement `runner_rows`** in the order of the mockup (`temp/mockup.html`, function `runnerCard`): name, jobs, machine, state, kind, zone, os, version, last seen, platforms, `mem_mb`, `cpu`, disk, tags, tag held, programs, programs-not-found, services, `max_job_timeout_s`, `min_mem_mb`, `min_free_disk_mb`, commands, secrets, job_env, enforcement, cache, unmet. `runner_card` maps `CardTone` to `Tone` and fills a `Card`. Rows with an empty value are skipped.
- [ ] **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat(cli): the runner card shows everything the broker matches on`.

### Task 5: Dashboard: the runner card from rows, one place for runners

**Files:**
- Modify: `crates/lr-proto/src/dashboard.rs` (`DashboardSnapshot.runner_cards: Vec<RunnerCardRows>`, `#[serde(default)]`), `crates/lr-cli/src/dashboard_model.rs` (fill it with `runner_rows`), `crates/lr-dashboard/src/page.js` (`fillRunner` renders rows; remove `renderRunners`, `renderBrokers`, `oldToggle` use if only the table used it; the `g r` and `g b` shortcuts; the help text), `crates/lr-dashboard/src/page.html` (tab buttons and sections `tab-runners`, `tab-brokers`, the key help line), `crates/lr-dashboard/src/page_graph.js` (`graphRunner` carries `warn` for programs not found or `unmet`; the label of a runner without tags becomes "no tags"; the machine carries `outbox` from `status.outbox`; a name filter), `crates/lr-dashboard/src/page.css` if needed.
- Test: `crates/lr-dashboard/tests/page_graph.rs`, `page_behaviour.rs`, `snapshot.rs`, `crates/lr-proto/tests/dashboard_model.rs`.

**Interfaces:**
- Produces: `pub struct RunnerCardRows { pub broker: String, pub runner: String, pub rows: Vec<CardRow> }`; page function `openRunner(broker, name)` (replaces `openNode(m, runner)` as the entry of a runner card).
- Consumes: `runner_rows` (Task 4).

- [ ] **Step 1: Write the failing tests**
  - `model: a_snapshot_has_runner_cards_and_an_older_snapshot_without_them_parses`.
  - `graph: the_machine_has_its_outbox`, `graph: a_runner_with_programs_not_found_has_a_warning_and_one_without_tags_says_no_tags`, `graph: a_name_filter_hides_machines_and_runners_that_do_not_match`.
  - `page: the_runner_card_lists_the_rows_of_the_model_and_has_no_field_list_of_its_own` (feed rows, read the card text).
  - `page: there_are_no_runners_or_brokers_tabs_and_g_r_does_nothing`.
  - `page: a_snapshot_without_runner_cards_shows_the_graph_and_no_card_error`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement.** The graph keeps its look and layout (rings, hub in the centre, links, tiles): change only the pieces above. The per-runner Queue figure is dropped.
- [ ] **Step 4: Run `rust-test` for `lr-dashboard` and `lr-proto`** (node must exist on the runner); expect PASS.
- [ ] **Step 5: Commit** `feat(dashboard): one runner card from rows; the Nodes graph replaces the Runners and Brokers tabs`.

### Task 6: The job card shows what the job needs

**Files:**
- Create: `crates/lr-cli/src/needs_rows.rs`.
- Modify: `crates/lr-proto/src/api.rs` (`JobNeeds`; `needs: Option<JobNeeds>` next to `requested` in `QueueItem` and `RunningView`, and in the history-details reply), `crates/lr-broker/src/engine/read.rs` (next to `requested_of`: `needs_of(job) -> JobNeeds`, only when `a.sees_fields()`; for a finished job read the stored order, see Task 7), `crates/lr-proto/src/dashboard.rs` (`DashboardJob.needs: Vec<CardRow>`), `crates/lr-cli/src/dashboard_model.rs`, `crates/lr-cli/src/commands/{view,history_cmd}.rs` (`status <job>`, `history show` print the rows), `crates/lr-dashboard/src/page.js` (`fillCard`: block "Needs from a runner" from `j.needs`).
- Test: `crates/lr-cli/tests/needs_rows.rs`, `crates/lr-broker/tests/read_api.rs`, `crates/lr-dashboard/tests/page_behaviour.rs`.

**Interfaces:**
- Produces: `pub struct JobNeeds { pub requirements: Requirements, pub args: BTreeMap<String, String> }`; `pub fn needs_rows(n: &JobNeeds) -> Vec<CardRow>`.

- [ ] **Step 1: Write the failing tests**
  - `rows_are_the_profile_keys`: labels in order `platform, timeout_s, mem_mb, cpu, disk_mb, programs, tags, exclusive, services, cache, commands, zones, variants, args, secrets`.
  - `exclusive_tags_are_not_repeated_in_tags_row_only_when_empty_row_is_skipped`: a job without services has no `services` row.
  - `args_are_shown_as_they_are`: `ref=feat/android`; a value that looks like a token is not masked.
  - `broker: a_reader_without_access_gets_no_needs` and `broker: the_owner_gets_needs_with_programs`.
  - `page: the_card_has_a_needs_block_and_an_older_snapshot_has_none`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement** `needs_rows` in the order above, units as in Task 4 (`mem_mb`, `disk_mb` in MB); `zones` lists the allowed set, `variants` the gate per zone; args come from the order spec.
- [ ] **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat: the job card shows the requirements of the order and its arguments`.

### Task 7: The verdict of a runner: `fit_list`, structured `explain`, `Fits`

**Files:**
- Create: `crates/lr-broker/src/engine/fits.rs`.
- Modify: `crates/lr-core/src/routing.rs` (`suitable_for`; `suitable` delegates), `crates/lr-proto/src/api.rs` (`RunnerFit`; `ReadReply::Explain.fits`; `ReadRequest::Fits`, `ReadReply::Fits`), `crates/lr-broker/src/engine/read.rs:383-443` (`explain` builds its text from the list), `crates/lr-broker/src/engine/mod.rs`, `crates/lr-hub` (route the new request through the hub like `Explain`), `crates/lr-store` read of `job_spec.order_json` for a finished job.
- Test: `crates/lr-core/tests/routing.rs`, `crates/lr-broker/tests/read_api.rs`.

**Interfaces:**
- Produces: `pub struct RunnerFit { pub runner: String, pub fits: bool, pub reasons: Vec<String>, pub state: RunnerLiveness }`; `pub fn suitable_for(client: &<type of QueueEntry::client>, req: &Requirements, runner: &RunnerView, site: &Site) -> Result<Zone, Mismatch>`; `pub(crate) fn Engine::fit_list(&self, viewer: &Viewer, client: &<same client type>, req: &Requirements) -> Vec<RunnerFit>`; `ReadRequest::Fits { needs: JobNeeds }`.
- Consumes: `JobNeeds` (Task 6).

- [ ] **Step 1: Write the failing tests**
  - `routing: suitable_for_equals_suitable_for_the_same_client_and_requirements`.
  - `broker: explain_lists_fitting_and_not_fitting_runners_with_reasons`: three runners, one fits; `fits` has three entries; reasons are `"android-emulator not found"`-style strings equal to `Mismatch` display.
  - `broker: the_explain_text_for_not_fitting_runners_is_unchanged`: the text line `runners that do not suit it: ...` equals what it was before.
  - `broker: an_offline_runner_that_fits_is_listed_as_fits_with_state_offline`; `broker: a_runner_offline_for_more_than_seven_days_is_left_out`.
  - `broker: a_reader_without_access_gets_no_fits`.
  - `broker: a_finished_job_is_judged_by_its_stored_order` and `broker: a_finished_job_with_no_readable_stored_order_has_no_fits_and_no_error`.
  - `broker: fits_request_returns_the_same_list_as_explain_for_the_same_requirements`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement.** `fit_list` calls `suitable_for` per runner (the decision of the scheduler); the long-offline cut uses the liveness and silence that `runner_infos` uses (`engine/inspect.rs`) and the 7 days of `lr_proto::LONG_OFFLINE_S`. For a job that is not queued the zone is judged relative to the client that asks (as `RunnerInfo.zone` is): state this in the doc comment. A finished job's requirements come from `job_spec.order_json`; verify first that it deserializes to the order with `requirements`, and that history pruning removes it together with the job (it cascades).
- [ ] **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat(broker): a structured verdict per runner for explain and for a requirements query`.

### Task 8: Dashboard: the Runners tab of a job card, links between cards, back arrow

**Files:**
- Modify: `crates/lr-abstractions/src/datasource.rs` (`DataSource::explain(&self, job: &JobId) -> Result<Vec<RunnerFit>, SourceError>`), `crates/lr-dashboard/src/server.rs` (route `/api/explain/{job}` next to `/api/log/{job}`, JSON `{"fits":[...]}`), `crates/lr-cli/src/dashboard.rs` (the live source implements it through the hub), `crates/lr-dashboard/src/page.js` (card tabs Details / Runners / Log; the `NAV` stack and back button; `openJob`, `openRunner`, `openMachine` push when called from inside the panel; links in the runner card `jobs` row, `tag held`, and the `Runner` field of the job card), `crates/lr-cli/src/runner_rows.rs` (the `jobs` row: running now and the last 5 finished, from the jobs of the model), `crates/lr-cli/src/commands/read_cmd.rs` (`runners <name>` prints the `jobs` rows without links).
- Test: `crates/lr-dashboard/tests/routes.rs`, `page_behaviour.rs`, `crates/lr-cli/tests/runner_rows.rs`.

**Interfaces:**
- Consumes: `RunnerFit`, `ReadRequest::Explain` (Task 7), `RunnerJob` (Task 4).

- [ ] **Step 1: Write the failing tests**
  - `route: explain_returns_the_fits_of_a_job_and_404_for_an_unknown_job`.
  - `page: the_runners_tab_lists_fits_and_does_not_fit_with_reasons_and_states` and `page: the_tab_is_on_a_queued_a_running_and_a_finished_job`.
  - `page: opening_the_tab_asks_for_one_job_only` (count the fetches: one per opened card, none per snapshot).
  - `page: an_older_broker_with_no_fits_hides_the_tab`.
  - `page: back_returns_to_the_card_it_came_from_with_its_tab` (job, tab Runners, runner, back: the Runners tab is open), `page: a_card_opened_from_the_page_has_no_back_arrow`, `page: close_clears_the_history`, `page: switching_a_tab_is_not_a_history_step`.
  - `rows: the_jobs_row_has_running_first_then_at_most_five_finished`; `page: the_job_card_runner_field_links_to_the_runner_card`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement** following the mockup (`temp/mockup.html`: `go`, `back`, `setTab`, `jobsOf`); the tab text above the list is "The runners as they are now."
- [ ] **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat(dashboard): the Runners tab of a job card, links between cards, a back arrow`.

### Task 9: `profile check` against the runners

**Files:**
- Modify: `crates/lr-cli/src/commands/profile_cmd.rs`, `crates/lr-cli/src/commands/profile_summary.rs`, `crates/lr-cli/src/commands/args.rs` (`ProfileAction::Check`: accept the options of `submit` that change requirements: `--arg`, `--zones`), `crates/lr-hub/src/orders.rs:214` (expose the derivation `Requirements::from_profile` for reuse), `crates/lr-cli/src/commands/variant_check.rs` (stays as the no-hub fallback).
- Test: `crates/lr-cli/tests/profile_summary.rs`, `crates/lr-cli/tests/variant_check.rs`.

- [ ] **Step 1: Write the failing tests**
  - `profile_check: lists_every_runner_of_the_hub_with_fits_or_does_not_fit_and_reasons` (hub test rig): output equals the lines of the Runners tab for the same requirements.
  - `profile_check: creates_no_order`.
  - `profile_check: without_a_hub_it_falls_back_to_the_local_runners_and_says_so_in_one_line`.
  - `profile_check: json_carries_the_same_list`.
  - `profile_check: an_arg_that_selects_a_variant_changes_the_verdict`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement**: derive the requirements as an order would (`Requirements::from_profile(&profile, platform)`), send `ReadRequest::Fits`, print per runner the same rows and wording as the tab (state next to the name; runners offline for more than 7 days left out); add `--json`.
- [ ] **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `feat(cli): profile check judges a profile against the runners of the hub`.

### Task 10: Docs and plugin

**Files:**
- Modify: `README.md` and `README.ru.md` (the runner card, `runners <name>`, the Nodes graph as the only place for runners, `profile check`, no `branch`), `docs/architecture.html` and `docs/architecture.en.html` (same changes; schema 7; the new read requests; the card rows; the Runners tab), `plugin/skills/status-runner/SKILL.md`, `plugin/skills/run/SKILL.md`, `plugin/skills/repo-setup/SKILL.md` and `reference.md` (`profile check` against the runners; `ref` as the way to name the code a run takes; labels of the cards), `plugin/shared/os/*.md` if they describe the card or the tabs.
- Test: `ci-docs` profile; `skills-lint` is not needed (the job `rust` runs).

- [ ] **Step 1: List every sentence about the runner card, the tabs Runners and Brokers, `g r`, `branch` and `profile check`** (`rg -n` over the files above) and write each change in both languages.
- [ ] **Step 2: Run `ci-docs`** (`localrunner submit ci-docs --as docs --arg ref=<branch> --detach`); expect green.
- [ ] **Step 3: Audit the plugin** against the five questions of AGENTS.md and keep the answers for the PR description (see `feedback_plugin_audit_before_pr`).
- [ ] **Step 4: Raise `version` in `plugin/.claude-plugin/plugin.json` and `plugin/.codex-plugin/plugin.json`** above the one on `main`, both equal; the number is agreed with the user, not guessed.
- [ ] **Step 5: Commit** `docs: runner card, job card, profile check against the runners; plugin follows`.

### Task 11: Acceptance and the pull request

- [ ] **Step 1: Run the local twins on the final commit** (pushed branch): `rust-fmt`, `rust-clippy`, `rust-unit` (or `rust-test-all` / `rust-test` per package if the runner refuses it, and say which in the PR), `ci-docs`; all green.
- [ ] **Step 2: Acceptance on an isolated state**: a temporary `--state-dir` and `--config-dir`, `localrunner init`, `up all`, open the dashboard and walk the mockup path: Queue, job card, Details with the Needs block, Runners tab, runner card, back arrow, Nodes graph, machine card with the outbox, search; `runners <name>`; `profile check`. Then `down` and remove the directories. Show the user and wait for "принято".
- [ ] **Step 3: Only after "принято": create the PR** (English title and body, no attribution; the answers of the plugin audit and the profile used for tests; close #234). Then watch its CI to the end.
