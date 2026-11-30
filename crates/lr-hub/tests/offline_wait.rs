mod common;

use common::broker::Script;
use common::*;
use lr_core::{JobId, Zone};
use lr_proto::{ReasonCode, RejectReason};

fn log_of(rig: &Rig, job: &JobId) -> String {
    String::from_utf8(rig.store.file(&log_path(job)).unwrap_or_default()).unwrap()
}

#[tokio::test]
async fn an_order_given_back_after_an_hour_offline_goes_to_another_broker_and_not_back_to_the_same()
{
    let mut rig = Rig::new();
    rig.policy.brokers.order = vec!["lan-a".into(), "lan-b".into()];
    rig.join("lan-a").await;
    rig.join("lan-b").await;
    let a = rig.broker("lan-a", Zone::Lan, Script::linux(Zone::Lan));
    let b = rig.broker("lan-b", Zone::Lan, Script::linux(Zone::Lan));
    rig.start();
    until(&a, "a connected", || a.resumed()).await;
    until(&b, "b connected", || b.resumed()).await;
    settle().await;
    let job = rig
        .cli()
        .await
        .submit(submit("remote", Some("linux")))
        .await;
    until(&a, "accepted by a", || a.orders().len() == 1).await;
    settle().await;
    a.returned(&job, ReasonCode::Rejected(RejectReason::RunnerOffline))
        .await;
    until(&b, "placed at b", || b.orders().len() == 1).await;
    assert_eq!(
        a.orders().len(),
        1,
        "not offered to the broker that gave it back"
    );
}

#[tokio::test]
async fn an_order_given_back_after_an_hour_offline_is_refused_with_that_reason_when_no_broker_is_left(
) {
    let mut rig = Rig::new();
    rig.join("lan-a").await;
    let a = rig.broker("lan-a", Zone::Lan, Script::linux(Zone::Lan));
    rig.start();
    until(&a, "a connected", || a.resumed()).await;
    settle().await;
    let job = rig
        .cli()
        .await
        .submit(submit("remote", Some("linux")))
        .await;
    until(&a, "accepted by a", || a.orders().len() == 1).await;
    settle().await;
    a.returned(&job, ReasonCode::Rejected(RejectReason::RunnerOffline))
        .await;
    settle().await;
    assert!(rig.active(&job).await.is_none());
    let log = log_of(&rig, &job);
    assert!(log.contains("rejected_runner_offline"), "{log}");
    assert_eq!(a.orders().len(), 1);
}
