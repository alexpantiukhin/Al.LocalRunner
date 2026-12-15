use clap::Parser;
use lr_cli::commands::profile_summary::{arg_lines, ArgSummary};
use lr_cli::render::Out;

const FILE: &str = r#"
[profile.unit]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test {ref} {mode}{? --features {feature}}"
timeout_s = 600
mem_mb = 1024
cpu = 1

[profile.unit.args.ref]
pattern = "[0-9a-f]{7,40}"

[profile.unit.args.mode]
one_of = ["debug", "release"]
default = "debug"

[profile.unit.args.feature]
many = true
default = "x"

[profile.opt]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test{? --package {package}}{? {test}}"
timeout_s = 60
mem_mb = 128
cpu = 1

[profile.opt.args.package]

[profile.opt.args.test]
many = true

[profile.plain]
zones = ["local", "shared", "lan", "remote"]
command = "echo"
timeout_s = 60
mem_mb = 128
cpu = 1
"#;

fn specs(profile: &str) -> Vec<ArgSummary> {
    let parsed = lr_core::parse_profile_file(FILE).unwrap();
    let p = parsed.profiles.iter().find(|p| p.name == profile).unwrap();
    p.args.iter().map(|a| ArgSummary::of(p, a)).collect()
}

#[test]
fn an_argument_without_a_default_is_required_and_the_rest_say_what_they_accept() {
    let a = specs("unit");
    let by = |n: &str| a.iter().find(|s| s.name == n).unwrap().clone();
    assert!(by("ref").required && by("ref").default.is_none());
    assert_eq!(by("ref").accepts(), "pattern [0-9a-f]{7,40}");
    assert!(!by("mode").required);
    assert_eq!(by("mode").accepts(), "one of debug|release");
    assert_eq!(by("mode").default.as_deref(), Some("debug"));
    assert!(by("feature").many);
    assert_eq!(by("feature").accepts(), "any");
}

#[test]
fn the_table_has_one_row_per_argument_and_a_profile_without_arguments_says_so() {
    let lines = arg_lines("unit", &specs("unit"), &Out::plain());
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(
        lines[1].contains("NAME") && lines[1].contains("REQUIRED") && lines[1].contains("MANY")
    );
    let none = arg_lines("plain", &specs("plain"), &Out::plain());
    assert_eq!(
        none,
        vec!["profile plain takes no arguments: `--arg` is refused for it".to_string()]
    );
}

#[test]
fn the_refusals_list_every_argument_the_profile_takes() {
    let parsed = lr_core::parse_profile_file(FILE).unwrap();
    let p = parsed.profiles.iter().find(|p| p.name == "unit").unwrap();
    let list = lr_core::declared_list(&p.args);
    assert!(
        list.contains("ref (required, pattern")
            && list.contains("mode (default debug, one of debug|release)"),
        "{list}"
    );
    assert_eq!(lr_core::declared_list(&[]), "none");
}

#[test]
fn profile_show_takes_a_name_and_json() {
    assert!(lr_cli::commands::Cli::try_parse_from([
        "localrunner",
        "profile",
        "show",
        "unit",
        "--json"
    ])
    .is_ok());
    assert!(lr_cli::commands::Cli::try_parse_from(["localrunner", "profile", "show"]).is_err());
}

#[test]
fn an_argument_used_only_in_optional_segments_is_not_required() {
    let a = specs("opt");
    assert!(
        a.iter().all(|s| !s.required && s.default.is_none()),
        "{a:?}"
    );
    assert!(
        a.iter().all(|s| s.used == lr_core::ArgUse::OptionalOnly),
        "{a:?}"
    );
    let required = specs("unit");
    let by = |n: &str| required.iter().find(|s| s.name == n).unwrap().clone();
    assert_eq!(by("ref").used, lr_core::ArgUse::Always);
    let lines = arg_lines("opt", &a, &Out::plain()).join("\n");
    assert!(lines.contains("optional segments only"), "{lines}");
}

#[test]
fn a_command_longer_than_the_cmd_exe_limit_is_warned_about() {
    let long = "x".repeat(8200);
    let file = format!("[profile.big]\nzones = [\"local\", \"shared\", \"lan\", \"remote\"]\ncommand = \"echo {long}\"\ntimeout_s = 60\nmem_mb = 128\ncpu = 1\n[profile.small]\nzones = [\"local\", \"shared\", \"lan\", \"remote\"]\ncommand = \"echo\"\ntimeout_s = 60\nmem_mb = 128\ncpu = 1\n");
    let parsed = lr_core::parse_profile_file(&file).unwrap();
    let find = |n: &str| parsed.profiles.iter().find(|p| p.name == n).unwrap();
    let warnings = lr_cli::commands::profile_summary::command_line_warnings(find("big"));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("8191") && warnings[0].contains("profile big"),
        "{warnings:?}"
    );
    assert!(lr_cli::commands::profile_summary::command_line_warnings(find("small")).is_empty());
}

#[test]
fn platform_sections_without_platforms_are_warned_about_and_show_names_the_served_platforms() {
    use lr_cli::commands::profile_cmd::platforms_line;
    use lr_cli::commands::profile_summary::platform_narrowing_warnings;
    let text = r#"
[profile.narrow]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test"
timeout_s = 60
mem_mb = 128
cpu = 1

[profile.narrow.platform.windows]
command = "cargo test --lib"

[profile.listed]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test"
timeout_s = 60
mem_mb = 128
cpu = 1
platforms = ["linux", "windows"]

[profile.listed.platform.windows]
command = "cargo test --lib"

[profile.open]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test"
timeout_s = 60
mem_mb = 128
cpu = 1
"#;
    let parsed = lr_core::parse_profile_file(text).unwrap();
    let by = |n: &str| {
        parsed
            .profiles
            .iter()
            .find(|p| p.name == n)
            .unwrap()
            .clone()
    };
    let warned = platform_narrowing_warnings(&parsed.profiles);
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(
        warned[0].contains("profile narrow") && warned[0].contains("limited to windows"),
        "{warned:?}"
    );
    assert!(platforms_line(&by("narrow")).contains("serves only windows"));
    assert_eq!(
        platforms_line(&by("listed")),
        "profile listed serves linux, windows"
    );
    assert_eq!(
        platforms_line(&by("open")),
        "profile open serves every platform"
    );
}
