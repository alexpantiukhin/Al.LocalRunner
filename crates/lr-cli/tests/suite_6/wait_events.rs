use lr_cli::commands::wait_events::{
    beat, event_line, heartbeat_line, heartbeat_wanted, line_json, needs_reexplain, phase_of,
    track_with, voiced, Pulse, HEARTBEAT_EVERY,
};
use lr_core::{JobId, JobState, StepState};
use lr_proto::{QueueEvent, ReasonCode, RejectReason, StepView};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn step(name: &str, state: StepState) -> StepView {
    StepView {
        ord: 0,
        name: name.into(),
        state,
        exit_code: None,
        started_at: None,
        finished_at: None,
        timeout_s: 60,
    }
}

#[test]
fn the_events_of_the_job_become_one_line_each_and_other_jobs_say_nothing() {
    let job = JobId("j1".into());
    let other = JobId("j2".into());
    let started = QueueEvent::JobStarted {
        job: job.clone(),
        runner: "r1".into(),
    };
    assert_eq!(event_line(&started, &job).unwrap(), "running on runner r1");
    assert!(event_line(&started, &other).is_none());
    let running = QueueEvent::StepChanged {
        job: job.clone(),
        step: step("build", StepState::Running),
    };
    assert_eq!(event_line(&running, &job).unwrap(), "step build");
    let passed = QueueEvent::StepChanged {
        job: job.clone(),
        step: step("build", StepState::Passed),
    };
    assert!(
        event_line(&passed, &job).is_none(),
        "a step is reported once, when it starts"
    );
    let finished = QueueEvent::JobFinished {
        job: job.clone(),
        state: JobState::Failed,
        reason: None,
    };
    assert_eq!(event_line(&finished, &job).unwrap(), "finished: failed");
}

#[test]
fn an_order_given_back_to_move_is_said_to_move_and_is_not_a_finished_run() {
    let job = JobId("j1".into());
    let moved = QueueEvent::JobFinished {
        job: job.clone(),
        state: JobState::Cancelled,
        reason: Some(ReasonCode::Moved),
    };
    let line = event_line(&moved, &job).unwrap();
    assert!(
        line.starts_with("moved:") && !line.contains("finished"),
        "{line}"
    );
    assert!(event_line(&moved, &JobId("j2".into())).is_none());
    let offline = QueueEvent::JobFinished {
        job: job.clone(),
        state: JobState::Cancelled,
        reason: Some(ReasonCode::Rejected(RejectReason::RunnerOffline)),
    };
    let line = event_line(&offline, &job).unwrap();
    assert!(
        line.starts_with("returned:") && !line.contains("finished"),
        "{line}"
    );
    let cancelled = QueueEvent::JobFinished {
        job: job.clone(),
        state: JobState::Cancelled,
        reason: Some(ReasonCode::CancelledByUser),
    };
    assert_eq!(event_line(&cancelled, &job).unwrap(), "finished: cancelled");
}

#[test]
fn the_queue_text_is_asked_again_when_the_queue_or_the_runners_changed() {
    let finished = QueueEvent::JobFinished {
        job: JobId("j2".into()),
        state: JobState::Passed,
        reason: None,
    };
    assert!(needs_reexplain(&finished));
    assert!(needs_reexplain(&QueueEvent::RunnerOnline {
        name: "r".into()
    }));
    assert!(needs_reexplain(&QueueEvent::RunnerOffline {
        name: "r".into()
    }));
    let step = QueueEvent::StepChanged {
        job: JobId("j2".into()),
        step: step("x", StepState::Running),
    };
    assert!(!needs_reexplain(&step));
}

#[test]
fn a_json_line_carries_the_job_and_the_text() {
    let line = line_json(&JobId("j1".into()), "running on runner r1");
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["job"], "j1");
    assert_eq!(value["event"], "running on runner r1");
}

async fn collected(
    every: Duration,
    pulse: Arc<Pulse>,
) -> (Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    let task = tokio::spawn(async move {
        beat(every, &pulse, |l| sink.lock().unwrap().push(l)).await;
    });
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    (lines, task)
}

async fn advance(by: Duration) {
    tokio::time::advance(by).await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

#[test]
fn the_heartbeat_line_names_the_elapsed_seconds_and_the_state() {
    assert_eq!(
        heartbeat_line(120, "running"),
        "still running, 120 s elapsed, state=running"
    );
    assert_eq!(HEARTBEAT_EVERY.as_secs(), 60);
}

#[test]
fn the_heartbeat_is_silent_in_a_terminal_and_with_json() {
    assert!(heartbeat_wanted(false, false, false));
    assert!(heartbeat_wanted(false, true, false));
    assert!(heartbeat_wanted(false, false, true));
    assert!(!heartbeat_wanted(false, true, true));
    assert!(!heartbeat_wanted(true, false, false));
}

#[tokio::test(start_paused = true)]
async fn one_line_comes_per_silent_interval() {
    let every = Duration::from_secs(10);
    let (lines, task) = collected(every, Arc::new(Pulse::default())).await;
    advance(Duration::from_secs(9)).await;
    assert!(lines.lock().unwrap().is_empty());
    advance(Duration::from_secs(1)).await;
    assert_eq!(
        *lines.lock().unwrap(),
        ["still running, 10 s elapsed, state=waiting"]
    );
    advance(every).await;
    assert_eq!(
        *lines.lock().unwrap(),
        [
            "still running, 10 s elapsed, state=waiting",
            "still running, 20 s elapsed, state=waiting"
        ]
    );
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_printed_line_restarts_the_silence_and_the_state_is_the_current_one() {
    let every = Duration::from_secs(10);
    let pulse = Arc::new(Pulse::default());
    let (lines, task) = collected(every, pulse.clone()).await;
    advance(Duration::from_secs(9)).await;
    pulse.set_job_state("j1", "running");
    pulse.spoke();
    advance(Duration::ZERO).await;
    advance(Duration::from_secs(9)).await;
    assert!(
        lines.lock().unwrap().is_empty(),
        "a line 9 s ago restarted the silence"
    );
    advance(Duration::from_secs(1)).await;
    assert_eq!(
        *lines.lock().unwrap(),
        ["still running, 19 s elapsed, state=running"]
    );
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn attaching_to_a_running_order_reports_running_from_the_first_line() {
    assert_eq!(phase_of("waits for runner r1"), "waiting");
    assert_eq!(phase_of("finished: passed"), "finished");
    assert_eq!(phase_of("running on runner r1, step build"), "running");
    let pulse = Arc::new(Pulse::default());
    pulse.set_job_state("j1", phase_of("running on runner r1"));
    let (lines, task) = collected(Duration::from_secs(10), pulse).await;
    advance(Duration::from_secs(10)).await;
    assert_eq!(
        *lines.lock().unwrap(),
        ["still running, 10 s elapsed, state=running"]
    );
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn several_orders_report_running_if_any_runs_and_finished_when_all_are_done() {
    let (a, b) = (JobId("a".into()), JobId("b".into()));
    let pulse = Arc::new(Pulse::default());
    pulse.set_job_state("a", "waiting");
    pulse.set_job_state("b", "waiting");
    let (lines, task) = collected(Duration::from_secs(10), pulse.clone()).await;
    advance(Duration::from_secs(10)).await;
    pulse.observe(
        &QueueEvent::JobStarted {
            job: b.clone(),
            runner: "r1".into(),
        },
        &b,
    );
    advance(Duration::from_secs(10)).await;
    let finished = |job: &JobId| QueueEvent::JobFinished {
        job: job.clone(),
        state: JobState::Passed,
        reason: None,
    };
    pulse.observe(&finished(&b), &b);
    assert_eq!(pulse.state(), "waiting");
    pulse.observe(&finished(&a), &a);
    assert_eq!(pulse.state(), "finished");
    assert_eq!(
        *lines.lock().unwrap(),
        [
            "still running, 10 s elapsed, state=waiting",
            "still running, 20 s elapsed, state=running"
        ]
    );
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn forwarded_output_postpones_the_next_heartbeat() {
    let every = Duration::from_secs(10);
    let pulse = Arc::new(Pulse::default());
    let (lines, task) = collected(every, pulse.clone()).await;
    let mut forwarded = Vec::new();
    {
        let mut sink = voiced(&pulse, |t: &str| forwarded.push(t.to_string()));
        advance(Duration::from_secs(9)).await;
        sink("output\n");
    }
    assert_eq!(forwarded, ["output\n"]);
    advance(Duration::ZERO).await;
    advance(Duration::from_secs(9)).await;
    assert!(lines.lock().unwrap().is_empty());
    advance(Duration::from_secs(1)).await;
    assert_eq!(lines.lock().unwrap().len(), 1);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn an_order_whose_first_explanation_failed_keeps_the_aggregate_from_finished() {
    let (a, b) = (JobId("a".into()), JobId("b".into()));
    let pulse = Arc::new(Pulse::default());
    pulse.expect("a");
    pulse.expect("b");
    pulse.set_job_state("b", phase_of("running on runner r1"));
    let (lines, task) = collected(Duration::from_secs(10), pulse.clone()).await;
    pulse.observe(
        &QueueEvent::JobFinished {
            job: b.clone(),
            state: JobState::Passed,
            reason: None,
        },
        &b,
    );
    assert_eq!(pulse.state(), "waiting", "{a} is not done");
    advance(Duration::from_secs(10)).await;
    advance(Duration::from_secs(10)).await;
    assert_eq!(
        *lines.lock().unwrap(),
        [
            "still running, 10 s elapsed, state=waiting",
            "still running, 20 s elapsed, state=waiting"
        ]
    );
    task.abort();
}

#[test]
fn a_hand_off_event_leaves_the_heartbeat_waiting_for_one_order_and_for_several() {
    let handoffs = [
        ReasonCode::Moved,
        ReasonCode::Rejected(RejectReason::RunnerOffline),
    ];
    for reason in handoffs {
        let job = JobId("j1".into());
        let other = JobId("j2".into());
        let pulse = Pulse::default();
        pulse.expect(&job.0);
        pulse.expect(&other.0);
        pulse.observe(
            &QueueEvent::JobStarted {
                job: job.clone(),
                runner: "r1".into(),
            },
            &job,
        );
        assert_eq!(pulse.state(), "running");
        let handed = QueueEvent::JobFinished {
            job: job.clone(),
            state: JobState::Cancelled,
            reason: Some(reason.clone()),
        };
        pulse.observe(&handed, &job);
        assert_eq!(pulse.state(), "waiting", "{reason:?}");
        let done = QueueEvent::JobFinished {
            job: other.clone(),
            state: JobState::Passed,
            reason: None,
        };
        pulse.observe(&done, &other);
        assert_eq!(pulse.state(), "waiting", "{reason:?}");
        let single = Pulse::default();
        single.expect(&job.0);
        single.observe(&handed, &job);
        assert_eq!(single.state(), "waiting", "{reason:?}");
        let single_done = QueueEvent::JobFinished {
            job: job.clone(),
            state: JobState::Passed,
            reason: None,
        };
        single.observe(&single_done, &job);
        assert_eq!(single.state(), "finished");
    }
}

#[test]
fn the_return_after_an_hour_names_both_causes() {
    let job = JobId("j1".into());
    let offline = QueueEvent::JobFinished {
        job: job.clone(),
        state: JobState::Cancelled,
        reason: Some(ReasonCode::Rejected(RejectReason::RunnerOffline)),
    };
    let line = event_line(&offline, &job).unwrap();
    assert!(
        line.contains("offline") && line.contains("had not reported their secrets"),
        "{line}"
    );
}

#[tokio::test(start_paused = true)]
async fn track_keeps_an_order_with_a_failed_first_explanation_as_waiting() {
    let a = JobId("a".into());
    let b = JobId("b".into());
    let pulse = Arc::new(Pulse::default());
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<QueueEvent>();
    let rx = Arc::new(tokio::sync::Mutex::new(rx));
    let (asked_tx, mut asked) = tokio::sync::mpsc::unbounded_channel::<()>();
    let jobs = vec![a.clone(), b.clone()];
    let tracked = pulse.clone();
    let task = tokio::spawn(async move {
        track_with(
            &jobs,
            &tracked,
            |job| async move {
                if job.0 == "a" {
                    Err("hub: no such job yet".to_string())
                } else {
                    Ok("waits for runner r1".to_string())
                }
            },
            || {
                let rx = rx.clone();
                let asked_tx = asked_tx.clone();
                async move {
                    let _ = asked_tx.send(());
                    rx.lock().await.recv().await
                }
            },
        )
        .await
    });
    let (lines, beating) = collected(Duration::from_secs(10), pulse.clone()).await;
    asked.recv().await.unwrap();
    assert_eq!(pulse.state(), "waiting");
    tx.send(QueueEvent::JobFinished {
        job: b.clone(),
        state: JobState::Passed,
        reason: None,
    })
    .unwrap();
    asked.recv().await.unwrap();
    assert_eq!(pulse.state(), "waiting", "a is still tracked");
    advance(Duration::from_secs(10)).await;
    advance(Duration::from_secs(10)).await;
    assert_eq!(
        *lines.lock().unwrap(),
        [
            "still running, 10 s elapsed, state=waiting",
            "still running, 20 s elapsed, state=waiting"
        ]
    );
    tx.send(QueueEvent::JobFinished {
        job: a.clone(),
        state: JobState::Passed,
        reason: None,
    })
    .unwrap();
    asked.recv().await.unwrap();
    assert_eq!(pulse.state(), "finished");
    task.abort();
    beating.abort();
}
