mod common;

use common::harness::*;
use lr_core::{JobId, JobState};
use lr_proto::*;
use std::time::Duration;

const ALEX: &str = "local:alex";
const POLICY: &str = "[grace]\nstart_s = 30\n";

async fn pass(h: &Harness, r: &Conn, hub: &Conn, secs: u64) {
    for _ in 0..secs {
        h.clock.advance(Duration::from_secs(1));
        hub.send(&HubToBroker::Heartbeat).await;
        h.heartbeat(r, "r1").await;
    }
}

#[tokio::test]
async fn an_order_the_runner_never_starts_goes_back_to_the_queue_and_is_assigned_again() {
    let h = Harness::start(POLICY);
    let mut r = h.member_runner("r1", "10.0.0.7", linux()).await;
    let mut hub = h.local_hub("alex").await;
    hub.send(&order("a", req(512, 1, 60))).await;
    hub.accepted().await;
    assert_eq!(r.assign().await.job, JobId("a".into()));
    r.acked(1).await;
    pass(&h, &r, &hub, 29).await;
    r.quiet().await;
    assert_eq!(
        h.job_row(ALEX, "a").await.unwrap().job.state,
        JobState::Running,
        "still within start_s"
    );
    pass(&h, &r, &hub, 2).await;
    assert_eq!(
        r.assign().await.job,
        JobId("a".into()),
        "the order is assigned again after start_s"
    );
}

#[tokio::test]
async fn an_order_the_runner_started_stays_with_it_past_start_s() {
    let h = Harness::start(POLICY);
    let mut r = h.member_runner("r1", "10.0.0.7", linux()).await;
    let mut hub = h.local_hub("alex").await;
    hub.send(&order("a", req(512, 1, 600))).await;
    hub.accepted().await;
    r.assign().await;
    r.send(&started("a", 1)).await;
    r.acked(1).await;
    pass(&h, &r, &hub, 120).await;
    r.quiet().await;
    assert_eq!(
        h.job_row(ALEX, "a").await.unwrap().job.state,
        JobState::Running
    );
}
