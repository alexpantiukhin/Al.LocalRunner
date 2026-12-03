use crate::common::loopback::layout;
use crate::common::TempDir;
use lr_cli::commands::upgrade_pool::config_refusal;
use lr_cli::init::runner_template;

fn write_runner(layout: &lr_cli::paths::Layout, name: &str, text: &str) {
    let dir = layout.runner_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("runner.toml"), text).unwrap();
}

#[test]
fn a_runner_whose_file_lacks_a_required_key_is_refused_before_anything_is_replaced() {
    let dir = TempDir::new("config-refusal-missing");
    let layout = layout(&dir);
    let template = runner_template(Some("/usr/bin"), Some("/home/x"));
    let without = template.replace("max_job_timeout_s = 3600", "");
    write_runner(&layout, "r1", &without);
    let why = config_refusal(&layout, "r1").expect("the file does not load");
    assert!(why.contains("max_job_timeout_s"), "{why}");
}

#[test]
fn a_runner_whose_file_loads_is_not_refused() {
    let dir = TempDir::new("config-refusal-ok");
    let layout = layout(&dir);
    write_runner(
        &layout,
        "r1",
        &runner_template(Some("/usr/bin"), Some("/home/x")),
    );
    assert_eq!(config_refusal(&layout, "r1"), None);
}

#[test]
fn a_runner_without_a_file_is_not_refused() {
    let dir = TempDir::new("config-refusal-none");
    let layout = layout(&dir);
    assert_eq!(config_refusal(&layout, "nobody"), None);
}
