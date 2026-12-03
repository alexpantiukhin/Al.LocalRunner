use lr_cli::commands::upgrade_cmd::owner_env_commands;

#[test]
fn a_role_started_through_systemd_gets_the_owner_of_the_lock_and_the_variable_is_cleared_after() {
    let (set, unset) = owner_env_commands("linux", 4321).unwrap();
    assert_eq!(set.0, "systemctl");
    assert_eq!(
        set.1,
        [
            "--user",
            "set-environment",
            "LOCALRUNNER_UPGRADE_LOCK_PID=4321"
        ]
    );
    let unset = unset.unwrap();
    assert_eq!(unset.0, "systemctl");
    assert_eq!(
        unset.1,
        [
            "--user",
            "unset-environment",
            "LOCALRUNNER_UPGRADE_LOCK_PID"
        ]
    );
}

#[test]
fn a_launchd_agent_gets_the_owner_and_keeps_it_because_launchctl_start_returns_before_the_spawn() {
    let (set, unset) = owner_env_commands("macos", 4321).unwrap();
    assert_eq!(set.0, "launchctl");
    assert_eq!(set.1, ["setenv", "LOCALRUNNER_UPGRADE_LOCK_PID", "4321"]);
    assert!(unset.is_none());
}

#[test]
fn other_systems_have_no_service_manager_environment_to_set() {
    assert!(owner_env_commands("windows", 1).is_none());
}
