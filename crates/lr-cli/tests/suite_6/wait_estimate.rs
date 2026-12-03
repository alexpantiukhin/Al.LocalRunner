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
