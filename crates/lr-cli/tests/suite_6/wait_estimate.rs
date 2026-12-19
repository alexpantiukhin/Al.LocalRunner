use lr_cli::commands::wait_estimate::{medians, typical_wait_s};
use lr_core::{JobId, JobState, Timestamp};
use lr_proto::{BlockingJob, JobSummary, WaitDetail};
use std::collections::BTreeMap;

fn run(profile: &str, started_s: u64, took_s: u64, state: JobState) -> JobSummary {
    let mut s: JobSummary = serde_json::from_value(serde_json::json!({
        "job": "j", "client_label": "", "state": "passed", "platform": null, "runner": null,
        "queued_at": 0, "started_at": null, "finished_at": null, "exit_code": null,
        "reason": null, "project": null, "label": null, "profile": null
    }))
    .unwrap();
    s.state = state;
    s.profile = Some(profile.into());
    s.started_at = Some(Timestamp(started_s * 1000));
    s.finished_at = Some(Timestamp((started_s + took_s) * 1000));
    s
}

fn blocker(profile: Option<&str>, running: bool, elapsed_s: u64) -> BlockingJob {
    BlockingJob {
        slot: None,
        job: JobId("j".into()),
        label: None,
        profile: profile.map(String::from),
        running,
        elapsed_s,
        timeout_s: 3600,
    }
}

#[test]
fn the_typical_duration_of_a_profile_is_the_median_of_its_passed_runs() {
    let history = vec![
        run("unit", 0, 100, JobState::Passed),
        run("unit", 0, 300, JobState::Passed),
        run("unit", 0, 200, JobState::Passed),
        run("unit", 0, 9000, JobState::Failed),
        run("lint", 0, 10, JobState::Passed),
    ];
    let m = medians(&history);
    assert_eq!(m["unit"], (200, 3));
    assert_eq!(m["lint"], (10, 1));
}

#[test]
fn a_running_blocker_counts_what_is_left_of_its_typical_run_and_a_queued_one_all_of_it() {
    let m: BTreeMap<String, (u64, usize)> = [
        ("unit".to_string(), (200, 5)),
        ("lint".to_string(), (30, 5)),
    ]
    .into();
    let detail = WaitDetail {
        blocking: vec![
            blocker(Some("unit"), true, 50),
            blocker(Some("lint"), false, 0),
        ],
        unnamed: 0,
        bound_s: 7000,
        typical_s: None,
    };
    assert_eq!(typical_wait_s(&detail, &m), Some(150 + 30));
}

#[test]
fn a_blocker_past_its_typical_run_counts_nothing_more() {
    let m: BTreeMap<String, (u64, usize)> = [("unit".to_string(), (200, 5))].into();
    let detail = WaitDetail {
        blocking: vec![blocker(Some("unit"), true, 500)],
        unnamed: 0,
        bound_s: 3000,
        typical_s: None,
    };
    assert_eq!(typical_wait_s(&detail, &m), Some(0));
}

#[test]
fn no_estimate_when_a_blocker_has_no_history_or_is_unnamed() {
    let m: BTreeMap<String, (u64, usize)> = [("unit".to_string(), (200, 5))].into();
    let strange = WaitDetail {
        blocking: vec![blocker(Some("new"), true, 1)],
        unnamed: 0,
        bound_s: 1,
        typical_s: None,
    };
    assert_eq!(typical_wait_s(&strange, &m), None);
    let hidden = WaitDetail {
        blocking: vec![blocker(Some("unit"), true, 1)],
        unnamed: 1,
        bound_s: 1,
        typical_s: None,
    };
    assert_eq!(typical_wait_s(&hidden, &m), None);
    let nameless = WaitDetail {
        blocking: vec![blocker(None, true, 1)],
        unnamed: 0,
        bound_s: 1,
        typical_s: None,
    };
    assert_eq!(typical_wait_s(&nameless, &m), None);
}

#[test]
fn the_status_line_names_the_typical_wait_next_to_the_bound() {
    use lr_cli::commands::view::wait_tail;
    let item = |typical_s| lr_proto::QueueItem {
        summary: run("unit", 0, 1, JobState::Queued),
        position: 1,
        wait_reason: Some("the runner is busy".into()),
        wait_code: Some("runner_busy".into()),
        priority: None,
        requested: None,
        detail: Some(WaitDetail {
            blocking: vec![blocker(Some("unit"), true, 10)],
            unnamed: 0,
            bound_s: 600,
            typical_s,
        }),
        needs: None,
    };
    let with = wait_tail(&item(Some(180)));
    assert!(with.contains("typically about 3 min"), "{with}");
    assert!(with.contains("no later than 10 min"), "{with}");
    assert!(!wait_tail(&item(None)).contains("typically"));
}

fn slot_blocker(elapsed_s: u64) -> BlockingJob {
    BlockingJob {
        job: JobId("ci (slot)".into()),
        label: None,
        profile: None,
        running: true,
        elapsed_s,
        timeout_s: 21600,
        slot: Some("ci".into()),
    }
}

fn slot_view() -> lr_proto::StatusView {
    lr_proto::StatusView {
        running: Vec::new(),
        queue: vec![lr_proto::QueueItem {
            summary: run("unit", 0, 1, JobState::Queued),
            position: 1,
            wait_reason: Some("needs 1024 MB, 0 free".into()),
            wait_code: Some("memory".into()),
            priority: None,
            requested: None,
            detail: Some(WaitDetail {
                blocking: vec![slot_blocker(360)],
                unnamed: 0,
                bound_s: 21240,
                typical_s: None,
            }),
            needs: None,
        }],
        recent: Vec::new(),
        pool: lr_proto::PoolLoad {
            used_mem_mb: 16384,
            total_mem_mb: 16384,
            used_cpu: 8,
            total_cpu: 8,
        },
        next: None,
        queue_total: Some(1),
        slots: vec![lr_proto::HeldSlot {
            runner: "ci".into(),
            held_since: Timestamp(0),
            held_s: 360,
            ttl_s: 21600,
            client_label: None,
            priority: None,
        }],
        waiting_slots: Vec::new(),
    }
}

#[test]
fn a_waiting_order_names_the_slot_that_holds_the_pool() {
    use lr_cli::commands::view::{status_text, wait_text};
    let view = slot_view();
    let text = status_text(&[("local".into(), view.clone())], Timestamp(400_000));
    assert!(
        text.contains("#1 waits for the slot of ci (held 6 min): needs 1024 MB, 0 free"),
        "{text}"
    );
    assert!(
        wait_text(&view.queue[0])
            .unwrap()
            .starts_with("waits for the slot of ci (held 6 min): needs 1024 MB, 0 free"),
        "{text}"
    );
}

#[test]
fn a_held_slot_is_a_running_row() {
    use lr_cli::commands::view::{status_json, status_text};
    let text = status_text(&[("local".into(), slot_view())], Timestamp(400_000));
    let row = text
        .lines()
        .find(|l| l.contains("ci (slot)"))
        .unwrap_or_else(|| panic!("no slot row: {text}"));
    assert!(row.contains("Running"), "{row}");
    assert!(row.contains("6m00s"), "{row}");
    assert!(row.contains("TTL 6h00m"), "{row}");
    let doc = status_json(&[("local".into(), slot_view())]);
    assert_eq!(doc["brokers"][0]["slots"][0]["runner"], "ci", "{doc}");
    assert_eq!(doc["brokers"][0]["slots"][0]["ttl_s"], 21600, "{doc}");
}

#[test]
fn the_bound_does_not_present_the_slot_ttl_as_the_hold() {
    use lr_cli::commands::view::wait_tail;
    let view = slot_view();
    let tail = wait_tail(&view.queue[0]);
    assert!(!tail.contains("no later than"), "{tail}");
    assert!(tail.contains("up to 5 h 54 min by the slot TTL"), "{tail}");
    assert!(!tail.contains("order ci (slot)"), "{tail}");
}

#[test]
fn the_bound_with_a_slot_and_an_order_ahead_names_both_parts() {
    use lr_cli::commands::view::wait_tail;
    let mut view = slot_view();
    let detail = view.queue[0].detail.as_mut().unwrap();
    detail.blocking.push(blocker(Some("unit"), false, 0));
    detail.bound_s = 21240 + 3600;
    let tail = wait_tail(&view.queue[0]);
    assert!(
        tail.contains("up to 6 h 54 min: 5 h 54 min of the remaining slot TTL plus 1 h 0 min of the timeouts of the jobs ahead"),
        "{tail}"
    );
    assert!(!tail.contains("by the slot TTL"), "{tail}");
}

#[test]
fn a_waiting_slot_is_a_waiting_row_with_what_it_waits_for() {
    use lr_cli::commands::view::{status_json, status_text};
    let mut view = slot_view();
    view.queue.clear();
    view.slots.clear();
    view.waiting_slots = vec![lr_proto::WaitingSlot {
        runner: "box-2".into(),
        waiting_since: Timestamp(0),
        waiting_s: 90,
        wait_reason: Some("needs 16384 MB, 15872 free".into()),
        wait_code: Some("memory".into()),
        client_label: None,
        priority: None,
        position: None,
    }];
    let text = status_text(&[("local".into(), view.clone())], Timestamp(400_000));
    assert!(!text.contains("(no jobs)"), "{text}");
    let row = text
        .lines()
        .find(|l| l.contains("box-2 (slot)"))
        .unwrap_or_else(|| panic!("no waiting slot row: {text}"));
    assert!(row.contains("Waiting"), "{row}");
    assert!(row.contains("1m30s"), "{row}");
    assert!(
        row.contains("slot of the unmanaged runner waits: needs 16384 MB, 15872 free"),
        "{row}"
    );
    let doc = status_json(&[("local".into(), view)]);
    let w = &doc["brokers"][0]["waiting_slots"][0];
    assert_eq!(w["runner"], "box-2", "{doc}");
    assert_eq!(w["waiting_s"], 90, "{doc}");
    assert_eq!(w["wait_reason"], "needs 16384 MB, 15872 free", "{doc}");
}
