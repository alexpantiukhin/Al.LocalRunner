mod common;

use common::harness::*;
use lr_proto::*;
use std::time::Duration;

const HOUR_S: u64 = 3600;
const STEP_S: u64 = 10;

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
    let mut passed = 0;
    while passed < HOUR_S - 1 {
        let step = STEP_S.min(HOUR_S - 1 - passed);
        h.clock.advance(Duration::from_secs(step));
        passed += step;
        hub.send(&HubToBroker::Heartbeat).await;
        let early = hub.sync().await;
        assert!(
            !early.iter().any(|m| matches!(m, BrokerToHub::Returned(_))),
            "{early:?}"
        );
    }
    h.clock.advance(Duration::from_secs(1));
    hub.send(&HubToBroker::Heartbeat).await;
    let back = returned(&mut hub).await;
    assert_eq!(back.job.0, "j1");
    assert_eq!(back.code, ReasonCode::Rejected(RejectReason::RunnerOffline));
    let ReadReply::Explain { text, .. } = hub
        .read(ReadRequest::Explain {
            job: back.job.clone(),
            client: None,
        })
        .await
    else {
        panic!("explain")
    };
    assert!(text.contains("rejected after waiting an hour"), "{text}");
    assert!(!text.contains("at intake"), "{text}");
}
