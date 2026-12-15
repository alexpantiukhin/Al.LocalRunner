mod common;

use common::broker::Script;
use common::*;
use lr_proto::{CliReply, CliRequest, DryRunVerdict, ReasonCode, RejectReason};

fn dry(profile: &str) -> lr_proto::SubmitRequest {
    let mut req = submit(profile, None);
    req.dry_run = true;
    req
}

#[tokio::test]
async fn a_dry_run_answers_with_the_verdict_and_places_nothing() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(dry("unit"))).await;
    match cli.reply().await {
        CliReply::DryRun {
            spec,
            verdict,
            runners,
            ..
        } => {
            assert_eq!(spec.profile, "unit");
            assert!(
                matches!(verdict, DryRunVerdict::Accepted { ref broker } if broker == "local"),
                "{verdict:?}"
            );
            assert!(runners.iter().any(|r| r.fits), "{runners:?}");
        }
        other => panic!("{other:?}"),
    }
    assert!(local.orders().is_empty(), "no order reaches the broker");
}

#[tokio::test]
async fn a_dry_run_names_the_refusal_the_broker_would_give() {
    let mut rig = Rig::new();
    let code = ReasonCode::Rejected(RejectReason::NoMatchingRunner);
    let local = rig.local_broker(
        Script::local_runner().refuses_the_probe(code.clone(), "the policy forbids it"),
    );
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(dry("unit"))).await;
    match cli.reply().await {
        CliReply::DryRun {
            verdict, runners, ..
        } => {
            match verdict {
                DryRunVerdict::Refused { code: got, detail } => {
                    assert_eq!(got, code);
                    assert!(detail.contains("the policy forbids it"), "{detail}");
                }
                other => panic!("{other:?}"),
            }
            assert!(
                runners
                    .iter()
                    .any(|r| !r.fits && r.note.contains("would refuse")),
                "{runners:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(local.orders().is_empty());
}
