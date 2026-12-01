use lr_core::{Dist, Timestamp};
use lr_proto::LoadReport;

#[test]
fn a_report_without_without_load_or_truncated_parses() {
    let older = r#"{"taken_at":2000,"since":1000,"brokers":[],"runners":[],"clients":[]}"#;
    let report: LoadReport = serde_json::from_str(older).expect("an older shape parses");
    assert_eq!(report.taken_at, Timestamp(2000));
    assert_eq!(report.since, Timestamp(1000));
    assert!(!report.truncated);
    assert!(report.without_load.is_empty());
    assert!(report.wait_ms.is_none());
}

#[test]
fn a_row_without_the_optional_figures_parses_and_a_report_round_trips() {
    let row = r#"{"name":"a","broker":null,"runners":1,"mem_mb":10,"cpu":1,"runs":2,"lost":0,"busy_ms":5}"#;
    let group: lr_proto::GroupReport = serde_json::from_str(row).expect("a short row parses");
    assert_eq!(group.runs, 2);
    assert!(group.mem_fill_bp.is_none());
    assert!(group.wait_ms.is_none());

    let mut wait = Dist::default();
    wait.record(40);
    let report = LoadReport {
        taken_at: Timestamp(2000),
        since: Timestamp(1000),
        truncated: true,
        brokers: vec![group],
        runners: Vec::new(),
        clients: Vec::new(),
        wait_ms: wait.summary(),
        without_load: vec!["old".into()],
    };
    let text = serde_json::to_string(&report).unwrap();
    let back: LoadReport = serde_json::from_str(&text).unwrap();
    assert_eq!(back, report);
}
