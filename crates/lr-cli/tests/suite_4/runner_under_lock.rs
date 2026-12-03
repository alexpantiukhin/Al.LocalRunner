use crate::common::loopback::layout;
use crate::common::TempDir;
use lr_cli::roles::{start_broker, start_runners};
use lr_cli::upgrade_lock::{lock_path, UpgradeLock};
use std::process::{Child, Command, Stdio};

fn long_lived() -> Child {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("ping");
        c.args(["-n", "120", "127.0.0.1"]);
        c
    } else {
        let mut c = Command::new("sleep");
        c.arg("120");
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("a long-lived process starts")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_runner_assembled_under_a_live_upgrade_lock_starts_in_drain_and_stays_while_it_runs() {
    let dir = TempDir::new("runner-under-lock");
    let layout = layout(&dir);
    let mut upgrade = long_lived();
    let lock = UpgradeLock {
        pid: upgrade.id(),
        start: lr_exec::process_start(upgrade.id()).unwrap_or(0),
        target: "9.9.9".into(),
        since: lr_core::Timestamp(1_700_000_000_000),
    };
    std::fs::create_dir_all(&layout.root).unwrap();
    std::fs::write(lock_path(&layout), serde_json::to_string(&lock).unwrap()).unwrap();
    let broker = start_broker(&layout, false).await.expect("broker starts");
    let runners = start_runners(&layout, Some("r1"), 1, None, false)
        .await
        .expect("runner starts");
    let left = tokio::time::timeout(std::time::Duration::from_millis(1500), runners.wait()).await;
    assert!(
        left.is_err(),
        "a runner started under a live lock waits for it instead of leaving"
    );
    let _ = upgrade.kill();
    let _ = upgrade.wait();
    broker.stop();
}
