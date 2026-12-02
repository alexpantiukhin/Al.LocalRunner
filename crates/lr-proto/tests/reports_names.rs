use lr_proto::reports_names;

#[test]
fn runners_from_0_18_report_the_names_of_their_secrets_and_job_variables() {
    assert!(reports_names("0.18.0"));
    assert!(reports_names("0.20.1 (protocol 2.0)"));
    assert!(reports_names("1.0.0"));
    assert!(!reports_names("0.17.9"));
    assert!(!reports_names("0.4.0"));
    assert!(!reports_names(""));
}
