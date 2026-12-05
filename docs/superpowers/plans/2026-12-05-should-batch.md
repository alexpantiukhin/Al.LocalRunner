# Should batch (#320 #318 #317 #315 #313 #310 #307 #309 #314 #316 #319) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close all open `should` issues and #309, #314, #316, #319 in one branch, with the design decisions the user took on 2026-12-05.

**Architecture:** Small independent changes in `lr-core`, `lr-broker`, `lr-proto`, `lr-cli` and the dashboard, each with its own tests; then the docs, the plugin and the version; then the manual check #318 on a real Actions runner. No new crate, no new protocol message except additive fields.

**Tech Stack:** Rust workspace (`crates/*`), the dashboard `crates/lr-dashboard/src/page.js`, Markdown/HTML docs, `plugin/`.

**Spec:** The issues #320, #318, #317, #315, #313, #310, #307, #309, #314, #316, #319 of the repository and the decisions below (there is no separate design file: AGENTS.md forbids design Markdown files). Branch `fix/should-309-314-316-319-batch`, worktree `.claude/worktrees/fix-should-309-314-316-319`, from `origin/main` `c22a8ef` (0.26.0).

## Global Constraints

- Everything on GitHub is English; the answer to the user is Russian; AGENTS.md and AI instructions are English.
- No comments in code except doc comments on public items; do not create files unless needed; read a file before editing it.
- Generic core: the daemon, queue and scheduler MUST NOT name a consumer, language, toolchain or test framework. **localrunner does not care about repositories or source access** (user ruling, #309 item 3 is rejected).
- Tests do not wait on real time: synchronize on an event, use a manual clock and `start_paused`; `crates/lr-cli/tests/wait_ratchet.rs` counts any `from_secs` of 30 s or more as a wait on real time.
- Heavy work (build, `cargo test`, clippy, gate) only through `localrunner` profiles (`rust-unit`, `rust-gate`, `rust-test` with `--timeout --mem --cpu`), submitted detached and awaited with a monitor; push the branch and pass `--arg ref=<branch>` before every submission; never restrict the zone. Subagents get this rule in their prompt.
- Reviews go through `codex exec` (read-only), not Claude subagents.
- The plugin follows the behavior (same PR); plugin version in both manifests must be higher than on `main` and equal; each README/architecture pair is edited in the same commit.
- Mixed fixes of one issue are committed with the issue number in the subject (`fix(#313): ...`). No agent attribution except the line the harness requires.
- Output texts quoted by the plugin and the READMEs are changed together with the code.

## Decisions (from the user, 2026-12-05)

- **#313:** refuse at intake (`rejected_no_matching_runner`) when no KNOWN runner, online or offline, declares a secret the order asks for. If only an offline runner declares it, the order waits and the waiting reason names that runner.
- **#310:** `secret list` takes secrets from the report of the runner, also for runners of remote brokers; `--broker` filters the output; the broker is printed in the row when runner names clash across brokers; a runner that does not answer is shown as not responding, without secrets; no `--config` flag.
- **#309 item 3** (a runner without source access): rejected, closed without a fix. **Item 2:** `wait` prints `still running, N s elapsed, state=...` to stderr once a minute when output is not a terminal. **Items 1 and 4:** check against the current release (#147, #287 are closed), close what is covered; add `zones: any (default)` to the job card and the missing parts of the waiting reason.
- **#320:** the waiting reason names the slot as the blocker (`detail.blocking` already has it); a held slot is a row `Running` in `status` and on the Queue tab; the estimate `no later than` does not present the slot TTL as the time the slot will be held.
- **#314:** `--platform` help (submit, run, profile check) names the accepted values and an unknown value is an error; the `cache` / `timeout_s` relation is documented.
- **#316:** `doctor` names the unmanaged runners from the `unmanaged` table of `broker.db` when the broker is unreachable (state unknown).
- **#319:** untrack `.github/scripts/__pycache__/*.pyc` (`.gitignore` already has `__pycache__/`).

## Models (agreed with the user, 2026-12-05)

Haiku 5.5 for tasks 1 and 12; Opus 5.5 for tasks 4 and 8; Sonnet 5.5 for every other task and for the manual check. Reviews: \`codex exec\` (read-only). The model fable is never used. The model of every dispatch is given explicitly.

## Review Focus

- #313: a secret declared only by an offline known runner must wait (not refuse); a secret declared by no known runner must refuse; a runner that is not registered at all is not "known".
- #313: an order without secrets and the existing refusals (memory, tags, timeout) keep their texts and codes.
- #310: two brokers with a runner of the same name; `--broker` with a name no broker has; an offline remote runner.
- #320: the JSON shape of `status --json` stays additive; a queue with a slot and ordinary running jobs at once; an expired or released slot disappears from the rows.
- #309/wait: no heartbeat when stdout is a terminal or with `--json`; the interval is checked with a manual clock.

---

### Task 1: Untrack the compiled Python files (#319)

**Files:** Modify: git index only (`.github/scripts/__pycache__/release_notes.cpython-311.pyc`, `test_release_notes.cpython-311.pyc`).

- [ ] **Step 1:** `git rm --cached` both files; `.gitignore` already lists `__pycache__/`, change nothing else.
- [ ] **Step 2:** Run the profile `ci-workflows` and check `git status` stays clean after it.
- [ ] **Step 3:** Commit `fix(#319): untrack compiled Python files`.

### Task 2: doctor names unmanaged runners without a broker (#316)

**Files:** Modify: `crates/lr-cli/src/doctor.rs` (the line near 922-932 with "if any"); Test: the `doctor` tests of `crates/lr-cli/tests` (find them next to the existing unreachable-broker test).

**Interfaces:** Produces: when the broker of a state directory is unreachable, the `doctor` line lists the names of the rows of the `unmanaged` table of that `broker.db` and says their state is unknown; with no rows it says there are none. The "if any" wording disappears.

- [ ] **Step 1:** Test `doctor_names_unmanaged_runners_when_the_broker_is_unreachable`: a state directory with a `broker.db` that has two unmanaged rows and no live broker; assert both names appear and "unknown" appears; a second test with no rows asserts the "none registered" wording.
- [ ] **Step 2:** Implement reading the table through the existing `lr-store` API (no new SQL outside the store crate).
- [ ] **Step 3:** Run the targeted test through `rust-test`; commit `fix(#316): doctor names the unmanaged runners when the broker is unreachable`.

### Task 3: --platform values and the cache/timeout note (#314)

**Files:** Modify: `crates/lr-cli/src/commands/args.rs` (the `--platform` doc at ~482 and the submit/run args), `crates/lr-cli/src/commands/profile_cmd.rs` (`profile check`, ~207, ~383), the platform type in `lr-core` (find it from `profile_cmd.rs`); `README.md` and `README.ru.md` (profile `cache` and `timeout_s`); `docs/architecture.html` and `docs/architecture.en.html` where the profile keys are described; Test: `crates/lr-cli/tests/suite_4/profile_summary.rs` style.

**Interfaces:** Produces: an unknown platform value is an error naming the accepted values (the same set the runner config accepts); the help of `--platform` on `submit`, `run` and `profile check` lists them.

- [ ] **Step 1:** Test `profile_check_refuses_an_unknown_platform` (`--platform bogus` fails, message lists the accepted values) and one for `submit`.
- [ ] **Step 2:** Implement one parser used by all three commands (a `value_parser` on the shared type, not three copies).
- [ ] **Step 3:** README/architecture text: a profile's `timeout_s` must cover a cold cache; how to recognise a cold-cache timeout (first run after the cache key changed, same step passes warm). Both languages.
- [ ] **Step 4:** Targeted tests, commit `fix(#314): ...`.

### Task 4: refuse an order whose secret no known runner declares (#313)

**Files:** Modify: `crates/lr-broker/src/engine/orders.rs` (intake, `Reject::NoMatchingRunner` at ~27 and ~407), `crates/lr-broker/src/engine/fits.rs`, `crates/lr-core/src/matching.rs` (the `Mismatch` for a secret, ~134 and ~197), `crates/lr-broker/src/engine/offline_wait.rs` (read it first: orders that wait only for offline runners); Test: `crates/lr-broker/tests/secrets.rs`.

**Interfaces:** Consumes: the runner registry of the broker (known runners, with liveness). Produces: at intake, an order is refused when every known runner fails `matching` and the secret mismatch is on all of them or the only remaining non-secret-failing runners do not exist; if some known OFFLINE runner would match once online, the order waits and the waiting reason names it (reuse `Wait::RunnerOffline`).

- [ ] **Step 1:** Tests in `secrets.rs`: `an_order_for_a_secret_no_known_runner_declares_is_refused_at_intake` (assert `RejectReason::NoMatchingRunner` and that the reasons name the secret per runner); `an_order_for_a_secret_only_an_offline_runner_declares_waits` (assert the order is queued and the reason names that runner); the existing memory refusal test keeps passing.
- [ ] **Step 2:** Implement. The hub path (`lr-hub`) must give the same verdict for the same registry; check `crates/lr-hub/src/orders.rs` and add a test there if the hub decides separately.
- [ ] **Step 3:** `localrunner status <job>` / `submit` print the refusal reasons (already generic); check the text names the secret.
- [ ] **Step 4:** Targeted tests, commit `fix(#313): ...`.

### Task 5: secret list from the report of the runner (#310)

**Files:** Modify: `crates/lr-cli/src/commands/secret_cmd.rs` (`list_lines` 195, `reported_states` 208, `reported_by_runner` 223, `list_lines_with` 256, the `ConfigSecrets` use), the clap definition of `secret list` in `crates/lr-cli/src/commands/args.rs`; Test: `crates/lr-broker/tests/secrets.rs` and a CLI test next to the existing `secret list` tests.

**Interfaces:** Produces: `secret list [RUNNER] [--broker B]` prints the secrets that each runner reports (local and remote brokers); `--broker` keeps only runners of that broker and errors for an unknown broker name; rows carry the broker name when two brokers have a runner of the same name; a runner that does not answer prints `not responding` and no secrets; the file-reading path (`ConfigSecrets`) is not used for `list`.

- [ ] **Step 1:** Tests: `secret_list_broker_flag_keeps_only_runners_of_that_broker`, `secret_list_shows_the_secrets_a_remote_runner_reports`, `secret_list_prints_the_broker_when_names_clash`, `secret_list_marks_an_unresponsive_runner`.
- [ ] **Step 2:** Implement; delete the dead file-based branch only if nothing else uses it.
- [ ] **Step 3:** Update the `secret list` help text, the README pair and the plugin skill that quotes it; commit `fix(#310): ...`.

### Task 6: job card zones and the waiting reason (#309 items 1 and 4)

**Files:** Modify: `crates/lr-cli/src/commands/view.rs` (job card, `wait_tail` 221), `crates/lr-proto/src/api.rs` (the card fields, only if a field is missing); Test: `crates/lr-cli/tests/suite_6/` (next to `wait_estimate.rs`).

**Interfaces:** Produces: a card of an order submitted without `--zones` prints `zones: any (default)`; a waiting order prints which runner is busy with which order and its position (verify first what #147/#287 already print: add only what is missing; if everything is covered, say so in the commit and only add the zones line).

- [ ] **Step 1:** Test `the_card_says_any_zone_when_zones_were_not_given`.
- [ ] **Step 2:** Implement; commit `fix(#309): the card says "any (default)" for the zones`.

### Task 7: wait prints a state line once a minute (#309 item 2)

**Files:** Modify: `crates/lr-cli/src/commands/jobs.rs` (`wait` 497, `wait_jobs` 651); Test: `crates/lr-cli/tests/suite_6/` with a manual clock.

**Interfaces:** Produces: `wait` writes `still running, N s elapsed, state=<state>` to stderr once per 60 s of silence when stderr or stdout is not a terminal; nothing in a terminal, nothing on stdout, `--json` output unchanged. The interval is a constant injectable in tests (no real sleep).

- [ ] **Step 1:** Test with `start_paused`: after 60 s of no event one line appears, after 120 s two lines, a state change resets the silence timer.
- [ ] **Step 2:** Implement with the existing time abstraction; the heartbeat is one function `heartbeat_line(elapsed_s: u64, state: &str) -> String`.
- [ ] **Step 3:** Commit `fix(#309): wait prints a state line once a minute`.

### Task 8: the slot is visible in the queue (#320)

**Files:** Modify: `crates/lr-proto/src/api.rs` (`BlockingJob` 429, the bound text ~502-505), `crates/lr-broker/src/engine/read.rs` (the status view, the slot row), `crates/lr-cli/src/commands/view.rs` (text of `status` and `status <job>`), `crates/lr-dashboard/src/page.js` (Queue tab rows, the wait cell, the `title` at ~129); Test: `crates/lr-broker/tests/slots.rs` (it already reads `.blocking` at ~221), `crates/lr-cli/tests/suite_6/wait_estimate.rs`, the dashboard tests next to `page.js`.

**Interfaces:** Produces: (1) the waiting reason of an order blocked by a slot reads `waits for the slot of <runner> (held <N>)`, in `status`, `status <job>` and the dashboard wait cell; (2) a held slot is one more row in the running jobs of `status` and the Queue tab: state `Running`, runner name, age, and the TTL, marked as a slot; (3) the `no later than` bound does not take the slot TTL as the time of the hold: it says "up to the slot TTL" or leaves the bound out; JSON fields are only added.

- [ ] **Step 1:** Tests: `a_waiting_order_names_the_slot_that_holds_the_pool` (broker test with a slot and an order), `a_held_slot_is_a_running_row`, `the_bound_does_not_present_the_slot_ttl_as_the_hold`, a dashboard test that the row and the wait text render.
- [ ] **Step 2:** Implement in the broker view first, then CLI text, then the page.
- [ ] **Step 3:** Update the plugin skill `status-runner` (it names unmanaged runners and slots) and the README pair; commit `fix(#320): ...`.

### Task 9: e2e race on runner registration (#315)

**Files:** Modify: the e2e helpers of `crates/lr-cli/tests/e2e/` and the test `selection::a_hub_only_laptop_refuses_a_lan_order_once_no_admissible_broker_is_left`; possibly a test hook in the broker or hub (find if an event "runner registered" already exists in the queue event stream).

**Interfaces:** Produces: the test waits for an event the code produces (a runner registered) before `submit`; no sleep, no polling.

- [ ] **Step 1:** Reproduce under load with the targeted run repeated (use `rust-test` with the test filter, many iterations in one order); record the failure rate before the fix in the commit message.
- [ ] **Step 2:** Add the signal and use it; repeat the run, record the rate after.
- [ ] **Step 3:** Commit `fix(#315): ...`.

### Task 10: flaky status_filters and named pipe restart (#307)

**Files:** Modify: `crates/lr-cli/tests/suite_5/status_filters.rs`, `crates/lr-cli/tests/common/hub_events.rs`, the broker restart helper used by the named-pipe test (Windows, `crates/lr-net/src/ipc_windows.rs` for the pipe release); keep `crates/lr-cli/tests/wait_ratchet.rs` green.

**Interfaces:** Produces: both tests synchronize on an event (a broker event for the first; the pipe released/re-listening for the second) and never raise a `HANG` bound.

- [ ] **Step 1:** Reproduce each under load (repeat runs); read `ipc_windows.rs` for how the pipe is created on restart and why "Access is denied (os error 5)" occurs (a pipe instance still open).
- [ ] **Step 2:** Implement the event-based wait or the minimal fix of the pipe handover; repeat runs.
- [ ] **Step 3:** Commit `fix(#307): ...`. If the named-pipe error is a real production defect, say it in the commit and in the PR.

### Task 11: bring the integration tests back under the budget (#317)

**Files:** Modify: the slowest integration tests (measure first), the budget check of the `rust` job stays at 120 s.

- [ ] **Step 1:** Run `rust-unit` with per-test durations (`-- -Z unstable-options --report-time` is not available on stable: use the CI log or time the test binaries per file); list the ten slowest.
- [ ] **Step 2:** Speed up the top ones (share a broker per file, drop redundant starts). Do not raise the budget.
- [ ] **Step 3:** Run `rust-unit` three times on the final state; the total time must be at most 100 s on an idle machine. Commit `fix(#317): ...`.

### Task 12: docs, plugin, release notes, version

**Files:** Modify: `README.md`, `README.ru.md`, `docs/architecture.html`, `docs/architecture.en.html` (every behavior above that they describe), the skills and `plugin/shared/os/*.md` that quote changed output (`status-runner`, `install-runner` for slots, the run skill for `wait`), `.github/release-notes.md`, `plugin/.claude-plugin/plugin.json`, `plugin/.codex-plugin/plugin.json`.

- [ ] **Step 1:** Run the plugin audit (five questions of AGENTS.md) and keep the answers for the PR description.
- [ ] **Step 2:** Plugin version: bump both manifests to \`0.27.0\` (agreed with the user on 2026-12-05). Only the plugin manifests change here; the crate versions are raised by the release pull request.
- [ ] **Step 3:** Release notes lines for each change (English only).
- [ ] **Step 4:** Run `ci-docs` and `skills-lint`; commit `docs: ...`.

### Task 13: manual check of the failure scenarios of #305 on a real runner (#318)

**Files:** none in the repository; results go to the issue #318 as comments.

- [ ] **Step 1:** Build the binary of the branch in a Linux container with `--init` and run the Unix-only tests (item 5a) through `localrunner`.
- [ ] **Step 2:** On `alexpantiukhin/lr305-hook-probe` with an Actions runner in Docker (prefix `lr305-`, fresh registration token, never the real `ci` runner): cancel of a waiting hook, `--max-wait`, TTL expiry, broker restart with a held slot, `.sh` hooks, hooks written by hand before `unmanaged add`. Use an isolated state directory, not the live service.
- [ ] **Step 3:** One comment per item in #318 with what was seen; a deviation from the documented behavior is filed as its own bug and fixed in this branch if small. Remove the container, volume and image by name.

### Task 14: slots in the queue views: waiting slot row, no virtual runner among the unsuitable, slot visible under a filter (tails 1-3 of the review of 2026-12-05)

**Files:** Modify: the broker read side (`crates/lr-broker/src/engine/read.rs` and the slot view code that Task 8 touched), `crates/lr-proto/src/api.rs`, `crates/lr-cli/src/view.rs`, `crates/lr-cli/src/commands/` (status), `crates/lr-dashboard/src/page.js`, tests next to them (`crates/lr-broker/tests/slots.rs`, lr-cli suite_6 view tests, the dashboard test), README pair, architecture pair, `plugin/skills/status-runner/SKILL.md`, `.github/release-notes.md`.

**Interfaces:** Consumes: Task 8 (a held slot is a Running row; the waiting reason names the slot via `detail.blocking`; JSON only gets additive fields).

User decisions (binding): (1) A slot that is WAITING (the hook asked, the pool is busy) is shown as a row in the queue: state Waiting, the unmanaged runner name, how long it waits, what it waits for, marked as a slot, in `status`, `status --json` (additive field) and on the Queue tab of the dashboard; today it appears only as `waiting` in the unmanaged block. (2) `status <job>` must not list the virtual runner of slots under "runners that do not suit it": the reason line naming the slot already says it. (3) Under a filter (project, label, source) of `status`, a held slot is still shown when some order that passes the filter is blocked by it (its `detail.blocking` names the slot); otherwise a slot is hidden as now.

- [ ] **Step 1:** Write failing tests: broker-side (a waiting slot appears among the queue rows with the new additive fields; the filtered status keeps the blocking slot and drops an unrelated one), CLI view (text of the waiting row), dashboard (Queue tab row and its details), status <job> (no virtual runner among the unsuitable).
- [ ] **Step 2:** Implement; keep every existing JSON field and text.
- [ ] **Step 3:** Update README pair, architecture pair and the status-runner skill and add a release notes line; commit `fix: ...` per decision.

### Task 15: `unmanaged add` takes `--max-wait` and `--ttl` (tail 4)

**Files:** Modify: the `unmanaged add` command and the hook writers (`crates/lr-cli/src/commands/` unmanaged code and the `write_hooks` module with its tests in `crates/lr-cli/tests/suite_6/`), README pair, architecture pair if they describe the hooks, `plugin/skills/install-runner/SKILL.md` (and `plugin/shared/os/*.md` if hooks are quoted), `.github/release-notes.md`.

**Interfaces:** the generated hooks already accept a max wait and a TTL for `localrunner slot acquire` (read the flags of `localrunner slot acquire --help` in the code): `unmanaged add` gets `--max-wait <duration>` and `--ttl <duration>` (only the one that is missing; `--ttl` may exist already) and writes them into the generated hooks in the same format the commands accept; no flag keeps today's hooks byte for byte.

- [ ] **Step 1:** Failing tests: hooks written with `--max-wait 20s` contain it for both `.cmd`/`.ps1` and `.sh`; without flags the files are unchanged; an invalid duration is refused with the existing duration error text.
- [ ] **Step 2:** Implement; the owner marker logic of `add`/`remove` is unchanged.
- [ ] **Step 3:** Docs and skill, release notes line; commit `feat: ...`.

### Task 16: test hook for the reaper period, `sender_gone` fast (tail 6)

**Files:** Modify: the reaper (find `CHECK_PERIOD_S` and `CONFIRM_AFTER_S` in `crates/`), `crates/lr-cli/tests/suite_5/` test `sender_gone`.

- [ ] **Step 1:** The `sender_gone` test takes about 7.3 s because the reaper period (5 s) and the confirm delay (2 s) run in real time. Add a test-only way to set the periods (a constructor parameter or a hook the test passes; production values and the spec 7.3 constants stay the defaults and are not changed) and make the test use short values. The test must synchronize on an event of the reaper (a reaped order, an SSE or queue event), not on sleeps; no from_secs of 30 s or more.
- [ ] **Step 2:** The same behavior is still checked (the order of a vanished sender is cancelled after the confirm delay); a second test keeps the default periods as constants (the values 5 and 2 are asserted without running them).
- [ ] **Step 3:** Commit `test: ...`; measure the `sender_gone` duration before and after and put it in the commit message.

### Task 17: a test through `track()` and the doctor message for an unsupported schema (tails 7 and 11)

**Files:** Modify: `crates/lr-cli/src/commands/wait_events.rs` tests / `crates/lr-cli/tests/suite_6/wait_events.rs`; `crates/lr-cli/src/doctor.rs` and `crates/lr-cli/tests/suite_2/doctor_checks.rs`.

- [ ] **Step 1 (tail 7):** Add a paused-clock test that drives `track()` itself with an explanation call that fails for the first request of one job (a fake of the explain call): the job stays in the tracked set as waiting, another job finishing does not make the aggregate finished, the heartbeat keeps printing. If `track()` cannot be driven without a seam, add the smallest seam (a parameter, not a hook in production paths).
- [ ] **Step 2 (tail 11):** When `doctor` opens `broker.db` read-only and the schema version differs from the build's, the doctor line must say the found version and the expected version and what to do (start the broker once so it migrates, or upgrade/downgrade the binary to match). Check the current text; add the missing parts; the test with the older-schema file asserts the text and that the file bytes are unchanged.
- [ ] **Step 3:** Commit `test: ...` and `fix: ...`.

---

### Final steps

- [ ] Run, on the final commit, the twins of the CI jobs: `rust-fmt`, `rust-clippy`, `rust-unit` (or `rust-test-all`), `ci-docs`, `skills-lint`, `ci-workflows`; the pull request is created only when all passed and the user has accepted the result locally.
- [ ] The pull request description answers the five plugin-audit questions, names the profiles used, notes the rejection of #309 item 3 and closes #320 #317 #316 #315 #314 #313 #310 #307 #319 (#309 and #318 per what is done).
