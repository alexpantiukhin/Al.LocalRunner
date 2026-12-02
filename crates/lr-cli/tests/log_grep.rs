use lr_cli::commands::log_cmd::grep_lines;

const LOG: &str = "a\nb\nERROR one\nc\nd\ne\nf\nERROR two\ng\n";

#[test]
fn only_the_matching_lines_without_context() {
    assert_eq!(grep_lines(LOG, "ERROR", 0), "ERROR one\nERROR two\n");
}

#[test]
fn context_lines_surround_each_match_and_distant_groups_are_told_apart() {
    assert_eq!(
        grep_lines(LOG, "ERROR", 1),
        "b\nERROR one\nc\n--\nf\nERROR two\ng\n"
    );
}

#[test]
fn overlapping_context_is_not_printed_twice_and_nothing_matching_is_empty() {
    assert_eq!(
        grep_lines(LOG, "ERROR", 3),
        "a\nb\nERROR one\nc\nd\ne\nf\nERROR two\ng\n"
    );
    assert_eq!(grep_lines(LOG, "absent", 2), "");
}

#[test]
fn log_takes_full_and_grep_but_not_both_with_tail_or_follow() {
    use clap::Parser;
    let parse = |args: &[&str]| {
        let mut v = vec!["localrunner", "log", "j1"];
        v.extend(args);
        lr_cli::commands::Cli::try_parse_from(v)
    };
    assert!(parse(&["--full"]).is_ok());
    assert!(parse(&["--grep", "x", "--around", "2"]).is_ok());
    assert!(parse(&["--full", "--tail", "5"]).is_err());
    assert!(parse(&["--grep", "x", "-f"]).is_err());
    assert!(parse(&["--around", "2"]).is_err());
}
