use lr_cli::host::{environment, in_container, in_container_at};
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
