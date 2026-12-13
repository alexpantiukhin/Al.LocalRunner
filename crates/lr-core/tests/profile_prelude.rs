use lr_core::{ignored_sections, parse_profiles};

const FILE: &str = r#"
[defaults]
prelude = "set -e"

[profile.unit]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test"
timeout_s = 60

[profile.gate]
zones = ["local", "shared", "lan", "remote"]
timeout_s = 60

[[profile.gate.steps]]
name = "fmt"
command = "cargo fmt --check"
timeout_s = 30

[[profile.gate.steps]]
name = "lint"
command = "cargo clippy"
timeout_s = 30
"#;

#[test]
fn the_prelude_comes_before_the_command_of_every_step() {
    let profiles = parse_profiles(FILE).unwrap();
    let unit = profiles.iter().find(|p| p.name == "unit").unwrap();
    assert_eq!(unit.steps[0].command, "set -e\ncargo test");
    let gate = profiles.iter().find(|p| p.name == "gate").unwrap();
    let commands: Vec<&str> = gate.steps.iter().map(|s| s.command.as_str()).collect();
    assert_eq!(
        commands,
        ["set -e\ncargo fmt --check", "set -e\ncargo clippy"]
    );
}

#[test]
fn the_prelude_reaches_platform_and_zone_variants() {
    let text = r#"
[defaults]
prelude = "set -e"

[profile.unit]
zones = ["local", "shared", "lan", "remote"]
command = "cargo test"
timeout_s = 60

[profile.unit.platform.windows]
command = "cargo test --lib"
"#;
    let profiles = parse_profiles(text).unwrap();
    let windows = &profiles[0].platform_overrides["windows"];
    assert_eq!(windows.command.as_deref(), Some("set -e\ncargo test --lib"));
}

#[test]
fn without_defaults_commands_stay_as_written() {
    let text = FILE.replace("[defaults]\nprelude = \"set -e\"\n", "");
    let profiles = parse_profiles(&text).unwrap();
    assert_eq!(
        profiles.iter().find(|p| p.name == "unit").unwrap().steps[0].command,
        "cargo test"
    );
}

#[test]
fn defaults_is_a_known_section_and_an_unknown_key_in_it_is_refused() {
    assert!(ignored_sections(FILE).unwrap().is_empty());
    let bad = FILE.replace("prelude", "preludes");
    assert!(parse_profiles(&bad).is_err());
}
