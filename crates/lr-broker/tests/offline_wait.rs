mod common;

use common::harness::*;
use lr_proto::*;
use std::time::Duration;

const HOUR_S: u64 = 3600;

async fn returned(hub: &mut Conn) -> Returned {
    loop {
        if let BrokerToHub::Returned(r) = hub.hub().await {
            return r;
        }
    }
}

async fn waiting_for_an_offline_runner() -> (Harness, Conn) {
    let h = Harness::start("");
    let r = h.member_runner("r1", "10.0.0.7", linux()).await;
    r.close().await;
    let mut hub = h.local_hub("alex").await;
    hub.until_runner("r1", false).await;
    hub.send(&order("j1", req(512, 1, 60))).await;
    hub.accepted().await;
    (h, hub)
}

#[tokio::test]
async fn an_order_that_waits_an_hour_for_offline_runners_is_given_back_with_its_reason() {
    let (h, mut hub) = waiting_for_an_offline_runner().await;
    h.clock.advance(Duration::from_secs(HOUR_S - 1));
    hub.send(&HubToBroker::Heartbeat).await;
    let early = hub.sync().await;
    assert!(
        !early.iter().any(|m| matches!(m, BrokerToHub::Returned(_))),
        "{early:?}"
    );
    h.clock.advance(Duration::from_secs(1));
    hub.send(&HubToBroker::Heartbeat).await;
    let back = returned(&mut hub).await;
    assert_eq!(back.job.0, "j1");
    assert_eq!(back.code, ReasonCode::Rejected(RejectReason::RunnerOffline));
}

#[tokio::test]
async fn a_suitable_runner_that_comes_online_takes_the_waiting_order_at_once_and_the_hour_is_moot() {
    let (h, mut hub) = waiting_for_an_offline_runner().await;
    h.clock.advance(Duration::from_secs(HOUR_S / 2));
    hub.send(&HubToBroker::Heartbeat).await;
    let mut r2 = h.member_runner("r2", "10.0.0.8", linux()).await;
    assert_eq!(r2.assign().await.job.0, "j1");
    h.clock.advance(Duration::from_secs(HOUR_S));
    hub.send(&HubToBroker::Heartbeat).await;
    let later = hub.sync().await;
    assert!(
        !later.iter().any(|m| matches!(m, BrokerToHub::Returned(_))),
        "{later:?}"
    );
}
