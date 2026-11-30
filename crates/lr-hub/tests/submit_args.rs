mod common;

use common::broker::Script;
use common::*;
use lr_core::Zone;
use lr_proto::{CliReply, CliRequest, ProtocolErrorCode};

fn with_args(
    profile: &str,
    platform: Option<&str>,
    args: &[(&str, &str)],
) -> lr_proto::SubmitRequest {
    let mut req = submit(profile, platform);
    req.args = args
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect();
    req
}

#[tokio::test]
async fn arg_fills_the_command_and_is_recorded() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    cli.submit(with_args(
        "targeted",
        None,
        &[("target", "alpha"), ("pkg", "core")],
    ))
    .await;
    cli.submit(with_args("targeted", None, &[])).await;
    until(&local, "orders sent", || local.orders().len() == 2).await;
    let first = &local.orders()[0].spec;
    assert_eq!(first.steps[0].command, "cargo test -p core alpha");
    assert_eq!(
        first.args,
        vec![
            ("target".to_string(), "alpha".to_string()),
            ("pkg".to_string(), "core".to_string())
        ]
    );
    let second = &local.orders()[1].spec;
    assert_eq!(second.steps[0].command, "cargo test all");
    assert!(second.args.is_empty());
}

#[tokio::test]
async fn commit_order_gets_substitution_too() {
    let mut rig = Rig::new();
    rig.join("lan1").await;
    let lan = rig.broker("lan1", Zone::Lan, Script::linux(Zone::Lan));
    rig.start();
    until(&lan, "connected", || lan.resumed()).await;
    rig.cli()
        .await
        .submit(with_args(
            "targeted-remote",
            Some("linux"),
            &[("target", "beta")],
        ))
        .await;
    until(&lan, "order sent", || lan.orders().len() == 1).await;
    assert_eq!(lan.orders()[0].spec.steps[0].command, "cargo test beta");
}

#[tokio::test]
async fn platform_override_command_gets_substitution() {
    let mut rig = Rig::new();
    let lan = rig.local_broker(Script::linux(Zone::Local));
    rig.start();
    until(&lan, "connected", || lan.resumed()).await;
    rig.cli()
        .await
        .submit(with_args(
            "targeted-override",
            Some("linux"),
            &[("target", "beta")],
        ))
        .await;
    until(&lan, "order sent", || lan.orders().len() == 1).await;
    assert_eq!(
        lan.orders()[0].spec.steps[0].command,
        "cargo test --linux beta"
    );
}

#[tokio::test]
async fn bad_arg_is_malformed_and_nothing_is_sent() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    let cases = [
        (with_args("targeted", None, &[("nope", "1")]), "nope"),
        (with_args("targeted", None, &[("target", "gamma")]), "gamma"),
        (with_args("targeted", None, &[("pkg", "Bad_1")]), "pkg"),
        (
            with_args("targeted", None, &[("target", "a"), ("target", "b")]),
            "target",
        ),
        (with_args("unit", None, &[("target", "a")]), "none"),
    ];
    for (req, word) in cases {
        cli.send(CliRequest::Submit(req)).await;
        match cli.reply().await {
            CliReply::Error(e) => {
                assert_eq!(e.code, ProtocolErrorCode::Malformed);
                assert!(e.message.contains(word), "{}", e.message);
            }
            other => panic!("{other:?}"),
        }
    }
    settle().await;
    assert!(local.orders().is_empty());
}

#[tokio::test]
async fn args_do_not_change_requirements() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    cli.submit(with_args("targeted", None, &[("target", "alpha")]))
        .await;
    let mut big = with_args("targeted", None, &[("target", "beta")]);
    big.mem_mb = Some(4096);
    cli.submit(big).await;
    until(&local, "orders sent", || local.orders().len() == 2).await;
    assert_eq!(local.orders()[0].spec.requirements.mem_mb, 1024);
    assert_eq!(local.orders()[1].spec.requirements.mem_mb, 4096);
}

#[tokio::test]
async fn profile_without_args_is_unchanged() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    rig.cli().await.submit(submit("unit", None)).await;
    until(&local, "order sent", || local.orders().len() == 1).await;
    let spec = &local.orders()[0].spec;
    assert_eq!(spec.steps[0].command, "make test");
    assert!(spec.args.is_empty());
}

#[tokio::test]
async fn empty_arg_warns_and_counts_as_not_given() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(with_args(
        "targeted",
        None,
        &[("target", ""), ("pkg", "")],
    )))
    .await;
    match cli.reply().await {
        CliReply::Submitted { warnings, .. } => assert_eq!(
            warnings,
            vec![
                "warning: argument `target` is empty and counts as not given".to_string(),
                "warning: argument `pkg` is empty and counts as not given".to_string(),
            ]
        ),
        other => panic!("{other:?}"),
    }
    until(&local, "order sent", || local.orders().len() == 1).await;
    let spec = &local.orders()[0].spec;
    assert_eq!(spec.steps[0].command, "cargo test all");
}

#[tokio::test]
async fn non_empty_arg_gives_no_empty_warning() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    cli.send(CliRequest::Submit(with_args(
        "targeted",
        None,
        &[("target", "alpha")],
    )))
    .await;
    match cli.reply().await {
        CliReply::Submitted { warnings, .. } => assert!(warnings.is_empty(), "{warnings:?}"),
        other => panic!("{other:?}"),
    }
    until(&local, "order sent", || local.orders().len() == 1).await;
}

#[test]
fn order_needs_narrows_the_zones_and_binds_the_args_into_the_step_commands() {
    let zoned = || {
        lr_core::parse_profiles(PROFILES)
            .unwrap()
            .into_iter()
            .find(|p| p.name == "zoned")
            .unwrap()
    };
    let alpha = [("target".to_string(), "alpha".to_string())];
    let all = lr_hub::order_needs(zoned(), None, None, &alpha).unwrap();
    assert!(
        all.commands.contains("cargo test alpha"),
        "{:?}",
        all.commands
    );
    assert!(all
        .commands
        .contains("git fetch origin alpha && cargo test alpha"));
    let local: std::collections::BTreeSet<Zone> = [Zone::Local].into();
    let near = lr_hub::order_needs(zoned(), None, Some(&local), &alpha).unwrap();
    assert_eq!(near.zones, Some(local));
    assert!(!near
        .commands
        .contains("git fetch origin alpha && cargo test alpha"));
    let beta = [("target".to_string(), "beta".to_string())];
    assert!(lr_hub::order_needs(zoned(), None, None, &beta)
        .unwrap()
        .commands
        .contains("cargo test beta"));
}

#[tokio::test]
async fn order_needs_equals_what_the_order_of_submit_carries() {
    let mut rig = Rig::new();
    let local = rig.local_broker(Script::local_runner());
    rig.start();
    let cli = rig.cli().await;
    let args = [("target", "alpha"), ("pkg", "core")];
    cli.submit(with_args("targeted", None, &args)).await;
    until(&local, "order sent", || local.orders().len() == 1).await;
    let spec = &local.orders()[0].spec;
    let profile = lr_core::parse_profiles(PROFILES)
        .unwrap()
        .into_iter()
        .find(|p| p.name == "targeted")
        .unwrap();
    let given: Vec<(String, String)> = args
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect();
    let mut want = spec.requirements.clone();
    want.commands = spec.all_steps().map(|s| s.command.clone()).collect();
    assert_eq!(
        lr_hub::order_needs(profile, None, None, &given).unwrap(),
        want
    );
}
