use lr_cli::commands::slow::{still_working, with_progress};
use std::time::Duration;

#[tokio::test(start_paused = true)]
async fn a_command_over_a_second_says_so_after_one_second_and_then_every_five() {
    let mut lines = Vec::new();
    let out = with_progress(
        "doctor",
        async {
            tokio::time::sleep(Duration::from_secs(12)).await;
            7
        },
        &mut |l| lines.push(l.to_string()),
    )
    .await;
    assert_eq!(out, 7);
    assert_eq!(
        lines,
        [
            "doctor: still working (1 s)",
            "doctor: still working (6 s)",
            "doctor: still working (11 s)"
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_fast_command_prints_nothing() {
    let mut lines = Vec::new();
    with_progress(
        "status",
        async { tokio::time::sleep(Duration::from_millis(900)).await },
        &mut |l| lines.push(l.to_string()),
    )
    .await;
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(
        still_working("status", Duration::from_secs(3)),
        "status: still working (3 s)"
    );
}
