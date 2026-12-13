use lr_core::{parse_profiles, Requirements};

const FILE: &str = r#"
[profile.build]
zones = ["local", "shared", "lan", "remote"]
timeout_s = 60
requires_env = ["CI"]

[[profile.build.steps]]
name = "compile"
command = "make"
timeout_s = 30
requires_env = ["JAVA_HOME"]

[[profile.build.steps]]
name = "publish"
command = "make publish"
timeout_s = 30
requires_env = ["NPM_REGISTRY", "JAVA_HOME"]
"#;

#[test]
fn the_variables_of_every_step_join_those_of_the_profile() {
    let profiles = parse_profiles(FILE).unwrap();
    let req = Requirements::from_profile(&profiles[0], None).unwrap();
    let names: Vec<&str> = req.env.iter().map(String::as_str).collect();
    assert_eq!(names, ["CI", "JAVA_HOME", "NPM_REGISTRY"]);
}

#[test]
fn a_step_variable_stays_on_its_step() {
    let profiles = parse_profiles(FILE).unwrap();
    assert_eq!(profiles[0].steps[0].requires_env, ["JAVA_HOME"]);
    assert_eq!(
        profiles[0].steps[1].requires_env,
        ["NPM_REGISTRY", "JAVA_HOME"]
    );
}
