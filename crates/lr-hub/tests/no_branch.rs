mod common;

use common::broker::{OnOrder, Script};
use common::*;
use lr_proto::{CliReply, CliRequest};

#[tokio::test]
async fn orders_from_one_directory_on_two_branches_without_ref_are_duplicates() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner().on_order(OnOrder::Silent));
    rig.start();
    let cli = rig.cli().await;
    let mut first = serde_json::to_value(CliRequest::Submit(submit("unit", None))).unwrap();
    first["identity"]["branch"] = serde_json::json!("one-branch");
    cli.send_raw(&first).await;
    assert!(matches!(cli.reply().await, CliReply::Submitted { .. }));
    until(&local, "first order reaches the broker", || {
        local.orders().len() == 1
    })
    .await;
    let mut second = serde_json::to_value(CliRequest::Submit(submit("unit", None))).unwrap();
    second["identity"]["branch"] = serde_json::json!("another-branch");
    cli.send_raw(&second).await;
    match cli.reply().await {
        CliReply::Submitted { warnings, .. } => assert!(
            warnings.iter().any(|w| w.contains("identical order")),
            "{warnings:?}"
        ),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_log_header_names_the_directory_and_has_no_branch_line() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner().on_order(OnOrder::Silent));
    rig.start();
    let cli = rig.cli().await;
    let mut req = submit("unit", None);
    req.identity.note = Some("why".into());
    let directory = format!("=== directory {} ===", req.identity.cwd.display());
    let job = cli.submit(req).await;
    until(&local, "order reaches the broker", || {
        local.orders().len() == 1
    })
    .await;
    let log = String::from_utf8(rig.store.file(&log_path(&job)).unwrap()).unwrap();
    assert!(log.contains("=== note: why ==="), "{log}");
    assert!(log.contains(&directory), "{log}");
    assert!(!log.contains("=== branch"), "{log}");
}
