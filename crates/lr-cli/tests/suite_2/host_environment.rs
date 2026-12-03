use lr_cli::host::{environment, in_container, in_container_at, os_name, os_name_from};
use lr_proto::RunnerEnvironment;
use std::path::PathBuf;

fn marker(name: &str, exists: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lr-host-env-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("marker");
    if exists {
        std::fs::write(&path, "").unwrap();
    } else {
        let _ = std::fs::remove_file(&path);
    }
    path
}

#[test]
fn a_marker_file_on_linux_means_a_container() {
    let path = marker("linux", true);
    assert!(in_container_at(true, &[path.as_path()]));
}

#[test]
fn a_marker_file_off_linux_is_ignored() {
    let path = marker("other", true);
    assert!(!in_container_at(false, &[path.as_path()]));
}

#[test]
fn no_marker_means_host() {
    let path = marker("none", false);
    assert!(!in_container_at(true, &[path.as_path()]));
    assert!(!in_container_at(true, &[]));
}

#[test]
fn the_environment_is_a_container_exactly_when_the_process_is_in_one() {
    let want = if in_container() {
        RunnerEnvironment::Container
    } else {
        RunnerEnvironment::Host
    };
    assert_eq!(environment(), want);
}

#[test]
fn linux_is_named_by_its_release_file() {
    let text =
        "NAME=\"Debian GNU/Linux\"\nPRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nID=debian\n";
    assert_eq!(
        os_name_from("linux", Some(text)),
        "Debian GNU/Linux 12 (bookworm)"
    );
    let plain = "PRETTY_NAME=Alpine Linux v3.20\n";
    assert_eq!(os_name_from("linux", Some(plain)), "Alpine Linux v3.20");
}

#[test]
fn linux_without_a_release_name_and_other_systems_are_named_by_the_system() {
    assert_eq!(os_name_from("linux", None), "linux");
    assert_eq!(os_name_from("linux", Some("ID=debian\n")), "linux");
    assert_eq!(
        os_name_from("windows", Some("PRETTY_NAME=\"x\"")),
        "windows"
    );
    assert_eq!(os_name_from("macos", None), "macos");
}

#[test]
fn this_machine_has_an_os_name() {
    assert!(!os_name().is_empty());
}
