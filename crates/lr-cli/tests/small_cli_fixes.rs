use clap::Parser;
use lr_cli::commands::args::label_flag_hint;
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
