mod common;

use common::broker::{OnOrder, Script};
use common::*;
use lr_proto::{Accepted, BrokerToHub, CliReply, CliRequest, ReasonCode, RejectReason};

fn held(profile: &str) -> lr_proto::SubmitRequest {
    let mut req = submit(profile, None);
    req.intake_wait_s = Some(5);
    req
}

#[tokio::test]
async fn the_answer_waits_for_the_broker_to_take_the_order() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner().on_order(OnOrder::Silent));
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(held("unit"))).await;
    until(&local, "order reaches the broker", || {
        local.orders().len() == 1
    })
    .await;
    settle().await;
    assert!(
        cli.recv_frame().await.is_none(),
        "no answer before the verdict"
    );
    let job = local.orders()[0].job.clone();
    local
        .send(BrokerToHub::Accepted(Accepted {
            job: job.clone(),
            order_seq: 1,
            waiting: None,
            timeout_trimmed_to: None,
        }))
        .await;
    assert_eq!(
        cli.reply().await,
        CliReply::Submitted {
            job,
            warnings: Vec::new()
        }
    );
}

#[tokio::test]
async fn a_refusal_is_the_answer_instead_of_a_job_id() {
    let mut rig = Rig::new();
    let code = ReasonCode::Rejected(RejectReason::NoMatchingRunner);
    let local = rig.local_broker(
        Script::local_runner().on_order(OnOrder::Reject(code.clone(), "no runner fits".into())),
    );
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(held("unit"))).await;
    match cli.reply().await {
        CliReply::Rejected { code: got, detail } => {
            assert_eq!(got, code);
            assert!(detail.contains("no runner fits"), "{detail}");
        }
        other => panic!("{other:?}"),
    }
    drop(local);
}

#[tokio::test]
async fn a_broker_that_does_not_answer_in_time_leaves_the_order_queued() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner().on_order(OnOrder::Silent));
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(held("unit"))).await;
    until(&local, "order reaches the broker", || {
        local.orders().len() == 1
    })
    .await;
    rig.step(6).await;
    match cli.reply().await {
        CliReply::Submitted { job, .. } => assert_eq!(job, local.orders()[0].job),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn without_the_hold_the_answer_comes_at_once() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner().on_order(OnOrder::Silent));
    rig.start();
    let cli = rig.cli().await;
    let job = cli.submit(submit("unit", None)).await;
    until(&local, "order reaches the broker", || {
        local.orders().len() == 1
    })
    .await;
    assert_eq!(local.orders()[0].job, job);
}

#[tokio::test]
async fn the_hub_list_of_refused_orders_honours_the_state_filter() {
    let mut rig = Rig::new();
    let code = ReasonCode::Rejected(RejectReason::NoMatchingRunner);
    let _local = rig.local_broker(
        Script::local_runner().on_order(OnOrder::Reject(code, "no runner fits".into())),
    );
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(held("unit"))).await;
    let _ = cli.reply().await;
    let ask = |state| lr_proto::CliRead {
        broker: Some("hub".into()),
        request: lr_proto::ReadRequest::History(lr_proto::HistoryFilter {
            state: Some(state),
            ..Default::default()
        }),
    };
    let count = |reply| match reply {
        CliReply::Read {
            reply: lr_proto::ReadReply::History { jobs, .. },
            ..
        } => jobs.len(),
        other => panic!("{other:?}"),
    };
    cli.send(CliRequest::Read(ask(lr_proto::JobState::Passed)))
        .await;
    assert_eq!(count(cli.reply().await), 0);
    cli.send(CliRequest::Read(ask(lr_proto::JobState::Rejected)))
        .await;
    assert_eq!(count(cli.reply().await), 1);
}

#[tokio::test]
async fn a_refused_order_is_listed_by_the_hub_for_its_owner_only() {
    let mut rig = Rig::new();
    let code = ReasonCode::Rejected(RejectReason::NoMatchingRunner);
    let _local = rig.local_broker(
        Script::local_runner().on_order(OnOrder::Reject(code.clone(), "no runner fits".into())),
    );
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(held("unit"))).await;
    let _ = cli.reply().await;
    cli.send(CliRequest::Read(lr_proto::CliRead {
        broker: Some("hub".into()),
        request: lr_proto::ReadRequest::History(lr_proto::HistoryFilter::default()),
    }))
    .await;
    match cli.reply().await {
        CliReply::Read {
            reply: lr_proto::ReadReply::History { jobs, .. },
            ..
        } => {
            assert_eq!(jobs.len(), 1, "{jobs:?}");
            assert_eq!(jobs[0].reason, Some(code));
        }
        other => panic!("{other:?}"),
    }
    let other = Cli::open(&rig.net, "bob").await;
    other
        .send(CliRequest::Read(lr_proto::CliRead {
            broker: Some("hub".into()),
            request: lr_proto::ReadRequest::History(lr_proto::HistoryFilter::default()),
        }))
        .await;
    match other.reply().await {
        CliReply::Read {
            reply: lr_proto::ReadReply::History { jobs, .. },
            ..
        } => assert!(jobs.is_empty(), "{jobs:?}"),
        other => panic!("{other:?}"),
    }
}
