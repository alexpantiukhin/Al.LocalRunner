use lr_cli::commands::upgrade_jobs::{own, Activity, RunningJob, WaitProgress};
use std::collections::BTreeSet;

fn job(id: &str, runner: &str) -> RunningJob {
    RunningJob {
        job: id.into(),
        runner: Some(runner.into()),
        running_ms: Some(300_000),
    }
}

fn mixed() -> Activity {
    Activity {
        running: vec![
            "j1 on local:r1 (tests)".into(),
            "j9 on vps:vps-1 (tests)".into(),
        ],
        running_jobs: vec![job("j1", "local:r1"), job("j9", "vps:vps-1")],
        queued: vec!["q1".into()],
        note: None,
    }
}

fn local() -> BTreeSet<String> {
    ["r1".to_string()].into()
}

#[test]
fn only_the_jobs_of_the_runners_this_upgrade_stops_block_it() {
    let blocking = mixed().blocking(&local());
    assert_eq!(blocking.running, vec!["j1 on local:r1 (tests)".to_string()]);
    assert_eq!(blocking.running_jobs.len(), 1);
    assert_eq!(blocking.running_jobs[0].job, "j1");
    assert_eq!(blocking.queued, vec!["q1".to_string()]);
}

#[test]
fn the_wait_counts_only_the_blocking_jobs() {
    let (_, lines) = WaitProgress::start(&mixed().blocking(&local()));
    assert!(
        lines[0].starts_with("waiting for 1 job to finish"),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 2, "{lines:?}");
}

#[test]
fn jobs_of_other_runners_are_named_as_not_waited_for() {
    let lines = mixed().elsewhere_lines(&local());
    assert_eq!(
        lines,
        vec!["running on runners this upgrade does not stop (not waited for): j9".to_string()]
    );
    assert!(Activity::default().elsewhere_lines(&local()).is_empty());
}

#[test]
fn the_refreshed_job_list_is_cut_to_the_blocking_jobs_too() {
    let kept = own(
        vec![job("j1", "local:r1"), job("j9", "vps:vps-1")],
        &local(),
    );
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].job, "j1");
}
