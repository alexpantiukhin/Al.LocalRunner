mod common;

use common::harness::*;
use lr_abstractions::ReserveRow;
use lr_core::{JobId, Timestamp};
use lr_proto::*;
use std::time::Duration;

fn hold(name: &str, mem_mb: u64, cpu: u32) -> ReserveRow {
    ReserveRow {
        name: name.into(),
        mem_mb,
        cpu,
        tags: Vec::new(),
        exclusive: Vec::new(),
        taken_at: Timestamp(0),
        expires_at: Timestamp(0),
        slot: false,
    }
}

#[tokio::test]
async fn a_reservation_holds_its_memory_of_the_pool_until_it_is_released() {
    let h = Harness::start("");
    let mut r = h
        .member_runner("r1", "10.0.0.7", caps(&["linux"], 16384, 8))
        .await;
    let mut agent = h.member_hub("laptop", "agent", "10.0.0.20").await;
    h.handle
        .reserve_take(hold("ci-runner-1", 12000, 4), 3600)
        .await
        .unwrap();
    agent.send(&order("big", req(6000, 1, 600))).await;
    assert!(
        agent.accepted().await.waiting.is_some(),
        "12000 of 16384 MB are held"
    );
    r.quiet().await;
    assert!(h.handle.reserve_release("ci-runner-1").await.unwrap());
    assert_eq!(r.assign().await.job, JobId("big".into()));
}

#[tokio::test]
async fn an_order_that_fits_beside_a_reservation_starts_at_once() {
    let h = Harness::start("");
    let mut r = h
        .member_runner("r1", "10.0.0.7", caps(&["linux"], 16384, 8))
        .await;
    let mut agent = h.member_hub("laptop", "agent", "10.0.0.20").await;
    h.handle
        .reserve_take(hold("ci-runner-1", 8000, 4), 3600)
        .await
        .unwrap();
    agent.send(&order("small", req(4000, 2, 600))).await;
    assert_eq!(agent.accepted().await.waiting, None);
    assert_eq!(r.assign().await.job, JobId("small".into()));
}

#[tokio::test]
async fn an_exclusive_tag_of_a_reservation_keeps_orders_with_that_tag_waiting() {
    let h = Harness::start("");
    let mut tagged = caps(&["linux"], 16384, 8);
    tagged.tags.insert("android-emulator".into());
    let mut r = h.member_runner("r1", "10.0.0.7", tagged).await;
    let mut agent = h.member_hub("laptop", "agent", "10.0.0.20").await;
    let mut row = hold("ci-runner-1", 1024, 1);
    row.exclusive = vec!["android-emulator".into()];
    h.handle.reserve_take(row, 3600).await.unwrap();
    let mut needs = req(512, 1, 600);
    needs.tags.insert("android-emulator".into());
    agent.send(&order("emu", needs)).await;
    assert!(agent.accepted().await.waiting.is_some());
    r.quiet().await;
    h.handle.reserve_release("ci-runner-1").await.unwrap();
    assert_eq!(r.assign().await.job, JobId("emu".into()));
}

#[tokio::test]
async fn a_reservation_that_is_never_released_lapses_with_its_time() {
    let h = Harness::start("");
    let mut r = h
        .member_runner("r1", "10.0.0.7", caps(&["linux"], 16384, 8))
        .await;
    let mut agent = h.member_hub("laptop", "agent", "10.0.0.20").await;
    h.handle
        .reserve_take(hold("ci-runner-1", 16000, 8), 60)
        .await
        .unwrap();
    agent.send(&order("j1", req(512, 1, 600))).await;
    assert!(agent.accepted().await.waiting.is_some());
    for _ in 0..3 {
        h.clock.advance(Duration::from_secs(21));
        h.heartbeat(&r, "r1").await;
    }
    h.poke().await;
    assert_eq!(r.assign().await.job, JobId("j1".into()));
    assert!(h.handle.reserve_list().await.unwrap().is_empty());
}

#[tokio::test]
async fn taking_the_same_name_again_replaces_the_reservation_and_restarts_its_time() {
    let h = Harness::start("");
    h.handle.reserve_take(hold("a", 1000, 1), 60).await.unwrap();
    h.clock.advance(Duration::from_secs(40));
    h.handle.reserve_take(hold("a", 2000, 2), 60).await.unwrap();
    h.clock.advance(Duration::from_secs(40));
    h.poke().await;
    let rows = h.handle.reserve_list().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].mem_mb, 2000);
}

#[tokio::test]
async fn a_reservation_survives_a_broker_restart_and_a_lapsed_one_does_not() {
    let h = Harness::start("");
    h.handle
        .reserve_take(hold("long", 1000, 1), 3600)
        .await
        .unwrap();
    h.handle
        .reserve_take(hold("short", 1000, 1), 30)
        .await
        .unwrap();
    h.clock.advance(Duration::from_secs(10));
    let again = h.restart().await;
    again.clock.advance(Duration::from_secs(60));
    again.poke().await;
    let names: Vec<String> = again
        .handle
        .reserve_list()
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, vec!["long".to_string()]);
}

#[tokio::test]
async fn an_empty_name_and_a_zero_time_are_refused() {
    let h = Harness::start("");
    assert!(h.handle.reserve_take(hold("", 1, 1), 60).await.is_err());
    assert!(h.handle.reserve_take(hold("a", 1, 1), 0).await.is_err());
    assert!(!h.handle.reserve_release("nobody").await.unwrap());
}

#[tokio::test]
async fn the_pool_reports_the_reservations_and_the_memory_they_hold() {
    let h = Harness::start("");
    let _r = h
        .member_runner("r1", "10.0.0.7", caps(&["linux"], 16384, 8))
        .await;
    let mut alex = h.local_hub("alex").await;
    let mut row = hold("ci-runner-1", 4096, 2);
    row.tags = vec!["android".into()];
    h.handle.reserve_take(row, 3600).await.unwrap();
    let ReadReply::Runners { pools, .. } = alex.read(ReadRequest::Runners).await else {
        panic!("runners")
    };
    let pool = &pools[0];
    assert_eq!(pool.mem_free_mb, 16384 - 4096);
    assert_eq!(pool.cpu_free, 8 - 2);
    assert_eq!(pool.reserves.len(), 1);
    assert_eq!(pool.reserves[0].name, "ci-runner-1");
    assert!(pool
        .held_tags
        .iter()
        .any(|t| t.tag == "android" && t.job == JobId("reserve:ci-runner-1".into())));
}
