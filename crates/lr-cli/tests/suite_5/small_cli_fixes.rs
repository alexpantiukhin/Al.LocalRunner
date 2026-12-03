use clap::Parser;
use lr_cli::commands::args::{label_flag_hint, newer_release_hint};
use lr_cli::commands::confirm::{confirm_short, Console};
use lr_cli::commands::Cli;

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

#[test]
fn a_label_flag_on_a_job_command_is_told_to_be_as() {
    for command in ["submit", "run", "wait", "jobs", "cancel", "status", "log"] {
        let hint = label_flag_hint(&words(&["localrunner", command, "--label", "x"])).unwrap();
        assert!(
            hint.contains("--as <label>") && hint.contains(command),
            "{hint}"
        );
    }
    assert!(label_flag_hint(&words(&["localrunner", "jobs", "--label=x"])).is_some());
}

#[test]
fn other_commands_keep_their_own_label_flag() {
    assert_eq!(
        label_flag_hint(&words(&["localrunner", "profile", "check", "--label", "x"])),
        None
    );
    assert_eq!(
        label_flag_hint(&words(&["localrunner", "client", "add", "--label", "x"])),
        None
    );
    assert_eq!(
        label_flag_hint(&words(&["localrunner", "jobs", "--as", "x"])),
        None
    );
}

#[test]
fn an_empty_value_is_accepted_in_the_equals_form() {
    assert!(Cli::try_parse_from(["localrunner", "wait", "j1", "--as="]).is_ok());
    assert!(Cli::try_parse_from(["localrunner", "jobs", "--as="]).is_ok());
}

fn ask(answer: &str, terminal: bool) -> (Result<bool, String>, String) {
    let mut input = std::io::Cursor::new(answer.as_bytes().to_vec());
    let mut out = Vec::new();
    let result = confirm_short(
        "x needs rights",
        "ask now?",
        false,
        &mut Console {
            terminal,
            input: &mut input,
            out: &mut out,
        },
    );
    (result, String::from_utf8(out).unwrap())
}

#[test]
fn the_short_question_takes_y_and_yes_and_shows_the_default() {
    for yes in ["y\n", "Y\n", "yes\n", "YES\n"] {
        let (r, out) = ask(yes, true);
        assert_eq!(r, Ok(true), "{yes:?}");
        assert_eq!(out, "ask now? [y/N]: ");
    }
    for no in ["\n", "n\n", "no\n", "ye\n"] {
        assert_eq!(ask(no, true).0, Ok(false), "{no:?}");
    }
    assert_eq!(
        ask("y\n", false).0,
        Err("x needs rights; confirm with --yes".into())
    );
}

#[test]
fn an_unknown_flag_may_belong_to_a_newer_release() {
    let hint = newer_release_hint("0.20.0");
    assert!(hint.contains("newer release"), "{hint}");
    assert!(hint.contains("0.20.0"), "{hint}");
    assert!(hint.contains("localrunner upgrade"), "{hint}");
}

#[test]
fn the_binary_adds_the_release_hint_to_an_unknown_flag() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_localrunner"))
        .args(["status", "--no-such-flag-of-a-newer-release"])
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("unexpected argument '--no-such-flag-of-a-newer-release'"),
        "{err}"
    );
    assert!(err.contains("localrunner upgrade"), "{err}");
    assert!(err.contains(env!("CARGO_PKG_VERSION")), "{err}");
}

#[test]
fn the_label_hint_stays_the_more_specific_one() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_localrunner"))
        .args(["jobs", "--label", "x"])
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--as <label>"), "{err}");
    assert!(!err.contains("localrunner upgrade"), "{err}");
}
