use crate::common::TempDir;
use crate::support::*;
use lr_cli::paths::Layout;
use lr_cli::roles::{start_broker, start_hub, start_runners};
use std::path::Path;

const ABSENT: &str = "e2e_absent";

fn profiles() -> String {
    format!(
        "[profile.p]\ncommand = \"true\"\ntimeout_s = 60\nmem_mb = 64\ncpu = 1\nsecrets = [\"{ABSENT}\"]\n"
    )
}

async fn cli(layout: &Layout, repo: &Path, args: &[&str]) -> (bool, String) {
    let out = tokio::process::Command::new(env!("CARGO_BIN_EXE_localrunner"))
        .args(["--state-dir"])
        .arg(&layout.root)
        .arg("--config-dir")
        .arg(&layout.config)
        .args(args)
        .current_dir(repo)
        .output()
        .await
        .expect("the binary runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn submit_refuses_a_secret_no_runner_declares_and_names_it_per_runner() {
    let dir = TempDir::new("e2e-secret-refusal");
    let allow = format!("[[secrets.allow]]\nlabel = \"{LABEL}\"\nnames = [\"{ABSENT}\"]\n");
    let layout = layout(&dir, "machine", &allow);
    add_runner(&layout, "r1");
    let broker = start_broker(&layout, false).await.expect("broker starts");
    let hub_role = start_hub(&layout, false).await.expect("hub starts");
    let runners = start_runners(&layout, Some("r1"), 1, None, false)
        .await
        .expect("runner starts");
    runner_online(&layout, "r1").await;
    let repo = repo(&dir, &profiles());

    let (ok, text) = cli(&layout, &repo, &["submit", "p", "--as", "e2e", "--detach"]).await;
    assert!(!ok, "{text}");
    assert!(text.contains("rejected_no_matching_runner"), "{text}");
    assert!(
        text.contains(&format!("secret {ABSENT} is not declared by the runner")),
        "{text}"
    );
    assert!(text.contains("r1: "), "{text}");
    let queue = status(&layout).await.expect("status").queue;
    assert!(queue.is_empty(), "{queue:?}");
    let (_, status_text) = cli(&layout, &repo, &["status"]).await;
    assert!(!status_text.contains("waits"), "{status_text}");

    runners.stopped().await;
    hub_role.stopped().await;
    broker.stopped().await;
    remove(dir).await;
}
