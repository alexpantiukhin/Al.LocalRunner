use crate::common::TempDir;
use crate::kit::*;
use crate::support::*;
use lr_cli::commands::args::UnmanagedKindArg;
use lr_cli::commands::{slot_cmd, unmanaged_cmd};
use lr_cli::os_service::Os;
use lr_cli::paths::Layout;
use lr_core::JobState;
use lr_proto::UnmanagedState;
use std::path::Path;
use std::time::Duration;

async fn slot_state(layout: &Layout) -> Option<UnmanagedState> {
    let all = runners(layout).await?;
    let ci = all.into_iter().find(|r| r.name.ends_with("ci"))?;
    Some(ci.unmanaged?.state)
}

async fn until_slot_state(layout: &Layout, want: UnmanagedState) {
    let reached = async {
        loop {
            if slot_state(layout).await == Some(want) {
                return;
            }
            tokio::task::yield_now().await;
        }
    };
    if tokio::time::timeout(HANG, reached).await.is_err() {
        panic!("the slot did not reach {want:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_workflow_slot_waits_for_a_running_order_and_the_order_after_it_waits_for_the_slot() {
    let dir = TempDir::new("e2e-slot");
    let gate = Gate::new().await;
    let release = Release::new(&[&gate]);
    let (main, roles) = machine(
        &dir,
        "main",
        "[pool]\nmem_mb = 1024\n",
        &["r1"],
        &runner_toml(),
    )
    .await;
    let profiles = format!(
        "{}\n{}",
        held_profile("running", &gate, 120, "mem_mb = 512\ncpu = 1\n"),
        echo_profile("after", "ran-after-the-slot", 60, "mem_mb = 256\ncpu = 1\n"),
    );
    let repo = repo(&dir, &profiles);
    let actions = dir.path().join("actions-runner");
    std::fs::create_dir_all(&actions).unwrap();
    let log = dir.path().join("hook.log");

    let added = unmanaged_cmd::add_with(
        &main,
        Path::new(env!("CARGO_BIN_EXE_localrunner")),
        Os::current(),
        "ci",
        UnmanagedKindArg::Actions,
        Some(&actions),
        Duration::from_secs(3600),
    )
    .await;
    assert_eq!(added.code, 0, "{added:?}");
    assert_eq!(slot_state(&main).await, Some(UnmanagedState::Idle));

    let (running_client, running) = submit(&main, &repo, "running", None).await;
    gate.started("running", "child").await;

    let acquiring = {
        let (layout, log) = (main.clone(), log.clone());
        tokio::spawn(async move {
            slot_cmd::acquire_with(&lr_exec::SystemClock, &layout, "ci", None, &log).await
        })
    };
    until_slot_state(&main, UnmanagedState::Waiting).await;
    assert!(!acquiring.is_finished(), "the slot waits for the running order");

    gate.open();
    let first = until_exit(running_client, &running, HANG).await;
    assert_eq!(first.state, JobState::Passed, "{first:?}");
    let hooked = tokio::time::timeout(HANG, acquiring)
        .await
        .expect("the slot is granted once the order ended")
        .unwrap();
    assert_eq!(hooked.code, 0, "{hooked:?}");
    assert!(
        hooked.stdout.iter().any(|l| l.starts_with("slot granted until")),
        "{hooked:?}"
    );
    assert_eq!(slot_state(&main).await, Some(UnmanagedState::Held));

    let (after_client, after) = submit(&main, &repo, "after", None).await;
    let waits = queued(&main, &after).await;
    assert!(waits.wait_reason.is_some(), "{waits:?}");

    let released = slot_cmd::release_with(&lr_exec::SystemClock, &main, "ci", &log).await;
    assert_eq!(released.code, 0, "{released:?}");
    let second = until_exit(after_client, &after, HANG).await;
    assert_eq!(second.state, JobState::Passed, "{second:?}");
    assert!(
        second.output.contains("ran-after-the-slot"),
        "{}",
        second.output
    );
    assert_eq!(slot_state(&main).await, Some(UnmanagedState::Idle));

    roles.stopped().await;
    drop(release);
    remove(dir).await;
}

#[test]
fn reserve_is_no_longer_a_command() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_localrunner"))
        .args(["reserve", "list"])
        .env("LOCALRUNNER_STATE_DIR", std::env::temp_dir().join("lr-e2e-no-state"))
        .output()
        .expect("the binary runs");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unrecognized subcommand 'reserve'"), "{err}");
}
