use lr_cli::commands::profile_summary::{
    summarize, summary_lines_for, totals, totals_line, Problem,
};

const FILE: &str = r#"
[profile.db]
zones = ["local", "shared", "lan", "remote"]
command = "run {? --x {x}}"
timeout_s = 60
services = ["postgres"]
cache = ["cargo"]

[profile.db.args.x]
default = "1"
"#;

fn summaries() -> Vec<lr_cli::commands::profile_summary::ProfileSummary> {
    lr_core::parse_profiles(FILE)
        .unwrap()
        .iter()
        .map(summarize)
        .collect()
}

#[test]
fn a_profile_with_only_a_service_does_not_read_as_no_resources() {
    let text = summary_lines_for(&summaries(), true).join("\n");
    assert!(!text.contains("none declared"), "{text}");
    assert!(
        text.contains("services postgres") && text.contains("cache (not a condition) cargo"),
        "{text}"
    );
}

#[test]
fn without_the_commands_a_profile_keeps_only_its_summary() {
    let short = summary_lines_for(&summaries(), false).join("\n");
    assert!(
        !short.contains("command:") && !short.contains("expanded"),
        "{short}"
    );
    assert!(short.contains("profile db"), "{short}");
    let full = summary_lines_for(&summaries(), true).join("\n");
    assert!(
        full.contains("command:") && full.contains("expanded"),
        "{full}"
    );
}

#[test]
fn the_totals_count_errors_and_warnings_and_the_line_is_plural_aware() {
    let p = |level: &'static str| Problem {
        profile: "a".into(),
        check: "secrets",
        level,
        message: "m".into(),
    };
    let t = totals(30, &[p("error"), p("warning"), p("warning")]);
    assert_eq!(totals_line(&t), "30 profiles, 1 error, 2 warnings");
    assert_eq!(
        totals_line(&totals(1, &[])),
        "1 profile, 0 errors, 0 warnings"
    );
}
