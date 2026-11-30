use lr_cli::commands::read_cmd::runner_card;
use lr_cli::render::Out;
use lr_cli::runner_rows::{runner_rows, RunnerJob};
use lr_core::{JobId, MachineRef, Timestamp, Zone};
use lr_proto::{
    CardRow, CardTone, HeldTag, RunnerInfo, RunnerKind, RunnerLiveness, ServiceReport,
    ServiceState, WireCapabilities, WireSecret, WireServiceStatus,
};
use std::collections::{BTreeMap, BTreeSet};

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn runner() -> RunnerInfo {
    RunnerInfo {
        name: "dev-win".into(),
        online: true,
        caps: WireCapabilities {
            platforms: set(&["windows"]),
            mem_mb: 32768,
            cpu: 16,
            disk_mb: 184320,
            programs: set(&["git", "cargo"]),
            tags: set(&["gradle"]),
            max_job_timeout_s: Some(3600),
            services: BTreeMap::from([("postgres".to_string(), WireServiceStatus::Unavailable)]),
            machine: Some(MachineRef("my-pc".into())),
            accept_min_mem_mb: None,
            accept_min_free_disk_mb: None,
            cache_max_mb: Some(2048),
            cache_used_mb: Some(512),
            service_mem_mb: BTreeMap::new(),
            commands: set(&["deploy"]),
            enforcement: Some("os".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            enforce_limit: true,
            programs_missing: BTreeSet::new(),
            environment: None,
            os: Some("Windows 11".into()),
            secrets: BTreeMap::from([(
                "NPM_TOKEN".to_string(),
                WireSecret {
                    source: "env".into(),
                    set: false,
                },
            )]),
            job_env: set(&["CI", "HOME"]),
        },
        last_seen: Some(Timestamp(1_700_000_000_000)),
        free_mem_mb: 19456,
        free_cpu: 12,
        held_tags: vec![HeldTag {
            tag: "gradle".into(),
            job: JobId("j4f2a".into()),
            exclusive: true,
        }],
        services: Vec::<ServiceReport>::new(),
        unmet: Vec::new(),
        liveness: Some(RunnerLiveness::Online),
        silent_for_s: Some(3),
        kind: Some(RunnerKind::Local),
        pool: Some("default".into()),
        can_start_now: Some(true),
        busy: Some(false),
        zone: Some(Zone::Local),
    }
}

fn row<'a>(rows: &'a [CardRow], label: &str) -> &'a CardRow {
    rows.iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label}: {rows:?}"))
}

fn labels(rows: &[CardRow]) -> Vec<String> {
    rows.iter().map(|r| r.label.clone()).collect()
}

#[test]
fn rows_use_the_config_keys_as_labels() {
    let mut r = runner();
    r.caps.accept_min_mem_mb = Some(1024);
    r.caps.accept_min_free_disk_mb = Some(2048);
    let found = labels(&runner_rows(&r, &[]));
    for key in [
        "mem_mb",
        "cpu",
        "max_job_timeout_s",
        "min_mem_mb",
        "min_free_disk_mb",
        "commands",
        "secrets",
        "job_env",
    ] {
        assert!(found.contains(&key.to_string()), "{key}: {found:?}");
    }
    assert!(!found.contains(&"memory".to_string()), "{found:?}");
}

#[test]
fn memory_is_in_mb_with_gb_in_brackets() {
    let rows = runner_rows(&runner(), &[]);
    assert_eq!(
        row(&rows, "mem_mb").value,
        "32768 (32 GB), free in the pool 19456"
    );
    assert_eq!(row(&rows, "disk").value, "184320 MB free (180 GB)");
}

#[test]
fn min_rows_appear_only_when_set() {
    let none = labels(&runner_rows(&runner(), &[]));
    assert!(!none.contains(&"min_mem_mb".to_string()));
    assert!(!none.contains(&"min_free_disk_mb".to_string()));
    let mut r = runner();
    r.caps.accept_min_mem_mb = Some(1024);
    r.caps.accept_min_free_disk_mb = Some(2048);
    let rows = runner_rows(&r, &[]);
    assert!(row(&rows, "min_mem_mb").value.starts_with("1024"));
    let disk = &row(&rows, "min_free_disk_mb").value;
    assert!(
        disk.starts_with("2048") && disk.contains("180 GB free now"),
        "{disk}"
    );
}

#[test]
fn programs_row_says_only_declared_programs_are_listed() {
    let rows = runner_rows(&runner(), &[]);
    let programs = &row(&rows, "programs").value;
    assert!(programs.starts_with("cargo, git"), "{programs}");
    assert!(
        programs.contains("only the programs declared"),
        "{programs}"
    );
}

#[test]
fn not_found_programs_are_a_warn_row() {
    let mut r = runner();
    r.caps.programs_missing = set(&["npm"]);
    let rows = runner_rows(&r, &[]);
    let missing = rows
        .iter()
        .find(|x| x.value.starts_with("programs not found"))
        .expect("a row");
    assert_eq!(missing.tone, CardTone::Warn);
    assert!(missing.value.contains("npm"));
}

#[test]
fn services_show_name_and_state_word() {
    let rows = runner_rows(&runner(), &[]);
    let s = row(&rows, "services");
    assert_eq!(s.value, "postgres: unavailable");
    assert_eq!(s.tone, CardTone::Warn);
    let mut live = runner();
    live.services = vec![ServiceReport {
        name: "postgres".into(),
        state: ServiceState::Idle,
        mem_mb: 100,
        remaining_s: None,
    }];
    assert_eq!(
        row(&runner_rows(&live, &[]), "services").value,
        "postgres: idle"
    );
}

#[test]
fn secrets_and_job_env_show_names_never_values() {
    let rows = runner_rows(&runner(), &[]);
    assert_eq!(row(&rows, "secrets").value, "NPM_TOKEN: env, not set");
    let env = &row(&rows, "job_env").value;
    assert!(env.starts_with("CI, HOME"), "{env}");
}

#[test]
fn unmet_row_keeps_the_low_disk_reason() {
    let mut r = runner();
    r.unmet = vec!["free disk 900 MB is below min_free_disk_mb 2048".into()];
    let rows = runner_rows(&r, &[]);
    let u = row(&rows, "unmet");
    assert_eq!(u.value, "free disk 900 MB is below min_free_disk_mb 2048");
    assert_eq!(u.tone, CardTone::Bad);
}

#[test]
fn jobs_row_lists_the_jobs_of_the_runner() {
    let jobs = vec![RunnerJob {
        job: JobId("j1".into()),
        state: "running".into(),
        profile: "rust-unit".into(),
    }];
    let rows = runner_rows(&runner(), &jobs);
    assert_eq!(row(&rows, "jobs").value, "j1 running (rust-unit)");
    assert!(!labels(&runner_rows(&runner(), &[])).contains(&"jobs".to_string()));
}

#[test]
fn cli_card_prints_the_same_labels_as_the_rows() {
    let mut r = runner();
    r.caps.accept_min_mem_mb = Some(1024);
    r.caps.accept_min_free_disk_mb = Some(2048);
    r.caps.programs_missing = set(&["npm"]);
    r.unmet = vec!["x".into()];
    let rows = runner_rows(&r, &[]);
    let card = runner_card(&r).lines(&Out::plain());
    assert_eq!(card.len(), rows.len());
    for (line, row) in card.iter().zip(&rows) {
        if row.label.is_empty() {
            assert!(line.trim_start().starts_with(&row.value), "{line}");
        } else {
            assert!(line.starts_with(&row.label), "{line} vs {}", row.label);
            assert!(line.ends_with(&row.value), "{line}");
        }
    }
}
