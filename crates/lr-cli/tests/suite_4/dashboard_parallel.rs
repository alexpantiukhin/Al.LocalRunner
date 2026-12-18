use lr_abstractions::fakes::{channel_pair, ManualClock};
use lr_abstractions::{Frame, Peer, PeerAccess, Transport};
use lr_cli::commands::view::read_all;
use lr_cli::dashboard_model::{detail_of, number_queue, QueueKey};
use lr_cli::ipc_client::IpcClient;
use lr_core::{Endpoint, JobId, JobState, Timestamp};
use lr_proto::{
    CliRead, CliReply, CliRequest, DashboardJob, DashboardList, DashboardSnapshot, IpcChannel,
    IpcOpenReply, JobSummary, ReadReply, ReadRequest, PROTOCOL_VERSION,
};
use std::sync::Arc;

async fn hub_answering_out_of_order() -> IpcClient {
    let peer = || Peer {
        endpoint: Endpoint::Ipc {
            os_user: "alex".into(),
        },
        key: None,
        access: PeerAccess::Local,
    };
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let (cli, hub) = channel_pair(clock, peer(), peer());
    tokio::spawn(async move {
        let _hello = hub.recv().await.expect("hello");
        let ready = IpcOpenReply::Ready {
            version: PROTOCOL_VERSION,
        };
        hub.send(Frame::json(&ready).unwrap()).await.unwrap();
        let mut asked = Vec::new();
        while asked.len() < 3 {
            let frame = hub.recv().await.unwrap();
            let req: CliRequest = lr_proto::decode(frame.as_bytes()).unwrap();
            asked.push(req);
        }
        for req in asked.into_iter().rev() {
            let CliRequest::Read(CliRead {
                broker: Some(b), ..
            }) = req
            else {
                panic!("read_all asked {req:?}");
            };
            let reply = if b == "slow" {
                CliReply::Error(lr_proto::ProtocolError {
                    code: lr_proto::ProtocolErrorCode::Unavailable,
                    message: "broker slow did not answer".into(),
                    supported: None,
                })
            } else {
                CliReply::Read {
                    broker: b,
                    reply: ReadReply::Failed {
                        message: "refused".into(),
                    },
                }
            };
            hub.send(Frame::json(&reply).unwrap()).await.unwrap();
        }
    });
    IpcClient::open(Box::new(cli), IpcChannel::Cli)
        .await
        .expect("the fake hub opens the channel")
}

#[tokio::test]
async fn every_answer_goes_to_the_request_of_its_broker_whatever_the_order() {
    let client = hub_answering_out_of_order().await;
    let got = read_all(
        &client,
        vec![
            ("a".into(), ReadRequest::Runners),
            ("slow".into(), ReadRequest::Runners),
            ("b".into(), ReadRequest::Runners),
        ],
    )
    .await;
    assert_eq!(got.len(), 3);
    assert!(
        matches!(&got[0], Ok(ReadReply::Failed { .. })),
        "{:?}",
        got[0]
    );
    let slow = got[1].as_ref().expect_err("the slow broker did not answer");
    assert!(
        slow.contains("broker slow") && slow.contains("did not answer"),
        "{slow}"
    );
    assert!(
        matches!(&got[2], Ok(ReadReply::Failed { .. })),
        "{:?}",
        got[2]
    );
}

fn queued(broker: &str, job: &str, priority: Option<i64>, queued_at: u64) -> DashboardJob {
    let summary = JobSummary {
        zone: None,
        priority,
        rule: None,
        job: JobId(job.into()),
        client_label: "dev".into(),
        state: JobState::Queued,
        platform: None,
        runner: None,
        queued_at: Timestamp(queued_at),
        started_at: None,
        finished_at: None,
        exit_code: None,
        reason: None,
        project: None,
        label: None,
        profile: None,
        source: None,
        note: None,
        cwd: None,
        timeout_s: None,
        github_run_url: None,
        peak_mem_mb: None,
        peak_disk_mb: None,
        labels: Vec::new(),
        cancelled_by: None,
    };
    DashboardJob {
        slot: None,
        waiting_slot: None,
        broker: Some(broker.into()),
        list: DashboardList::Queued,
        position: Some(1),
        detail: detail_of(summary, Vec::new(), None),
        last_lines: Vec::new(),
        stale: false,
        wait_code: None,
        priority,
        requested: None,
        needs: Vec::new(),
    }
}

#[test]
fn the_queue_of_all_brokers_is_one_sequence_by_priority_then_age() {
    let mut snap = DashboardSnapshot {
        taken_at: Timestamp(0),
        brokers: Vec::new(),
        jobs: vec![
            queued("local", "a", None, 10),
            queued("vps", "b", Some(5), 30),
            queued("vps2", "c", None, 5),
            queued("local", "d", None, 20),
        ],
        runners: Vec::new(),
        runner_cards: Vec::new(),
        history_page: None,
        queue_count: None,
    };
    let order: Vec<QueueKey> = Vec::new();
    number_queue(&mut snap, &order);
    assert!(
        snap.jobs.iter().all(|j| j.position == Some(1)),
        "an empty order changes nothing"
    );
    let keys = |j: &DashboardJob| {
        (
            std::cmp::Reverse(j.priority.unwrap_or(0)),
            j.detail.summary.queued_at,
            j.broker.clone().unwrap(),
            j.detail.summary.job.0.clone(),
        )
    };
    let mut order: Vec<QueueKey> = snap.jobs.iter().map(keys).collect();
    order.sort();
    number_queue(&mut snap, &order);
    let n = |id: &str| {
        snap.jobs
            .iter()
            .find(|j| j.detail.summary.job.0 == id)
            .and_then(|j| j.position)
    };
    assert_eq!(
        (n("b"), n("c"), n("a"), n("d")),
        (Some(1), Some(2), Some(3), Some(4))
    );
}
