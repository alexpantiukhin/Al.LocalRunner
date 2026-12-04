use crate::common::loopback::layout;
use crate::common::TempDir;
use lr_abstractions::{Frame, Listener, Transport};
use lr_cli::commands::args::UnmanagedKindArg;
use lr_cli::commands::unmanaged_cmd::{add_with, remove_with, Reported};
use lr_cli::os_service::Os;
use lr_cli::paths::Layout;
use lr_cli::unmanaged_hooks::{
    remove_env, write_env, write_hooks, EnvChange, HookFiles, JOB_COMPLETED_VAR, JOB_STARTED_VAR,
};
use lr_net::{IpcAccess, IpcListener};
use lr_proto::{
    BrokerToHub, HubToBroker, UnmanagedDone, UnmanagedKind, Welcome, HEARTBEAT_INTERVAL_S,
    PROTOCOL_VERSION,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

const TTL: Duration = Duration::from_secs(6 * 3600);

fn exe() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\Program Files\Al.LocalRunner\localrunner.exe")
    } else {
        PathBuf::from("/opt/al local/localrunner")
    }
}

fn spaced_runner_dir(dir: &TempDir) -> PathBuf {
    let runner = dir.path().join("Some One").join("actions-runner");
    std::fs::create_dir_all(&runner).unwrap();
    runner
}

async fn send(t: &dyn Transport, msg: BrokerToHub) {
    t.send(Frame::json(&msg).unwrap()).await.unwrap();
}

async fn broker(layout: &Layout) -> IpcListener {
    layout.prepare_ipc().unwrap();
    IpcListener::bind(&layout.broker_ipc(), IpcAccess::OwnerOnly)
        .await
        .expect("broker IPC")
}

async fn serve(listener: &IpcListener, reply: BrokerToHub) -> HubToBroker {
    let t = listener.accept().await.expect("a connection");
    let frame = t.recv().await.expect("hello");
    match lr_proto::decode::<HubToBroker>(frame.as_bytes()).unwrap() {
        HubToBroker::Hello(h) => assert!(h.slot_only && h.capabilities.is_none(), "{h:?}"),
        other => panic!("the first message is {other:?}"),
    }
    send(
        &*t,
        BrokerToHub::Welcome(Welcome {
            version: PROTOCOL_VERSION,
            zone: None,
            heartbeat_s: HEARTBEAT_INTERVAL_S,
            broker_lost_kill_s: None,
            broker_version: None,
        }),
    )
    .await;
    let frame = t.recv().await.expect("the order");
    let msg: HubToBroker = lr_proto::decode(frame.as_bytes()).unwrap();
    send(&*t, reply).await;
    t.close().await;
    msg
}

fn done(name: &str, dir: Option<&Path>) -> BrokerToHub {
    BrokerToHub::UnmanagedDone(UnmanagedDone {
        name: name.into(),
        warnings: Vec::new(),
        dir: dir.map(|d| d.display().to_string()),
    })
}

async fn added(layout: &Layout, runner: &Path, kind: UnmanagedKindArg) -> (Reported, HubToBroker) {
    let listener = broker(layout).await;
    let exe = exe();
    let (out, msg) = tokio::join!(
        add_with(layout, &exe, Os::current(), "ci", kind, Some(runner), TTL),
        serve(&listener, done("ci", None))
    );
    (out, msg)
}

#[test]
fn write_hooks_quotes_a_directory_with_spaces() {
    let dir = TempDir::new("hooks-quote");
    let runner = spaced_runner_dir(&dir);
    let os = Os::current();
    let files = write_hooks(os, &runner, &exe(), "ci").unwrap();
    let started = std::fs::read_to_string(&files.started).unwrap();
    let completed = std::fs::read_to_string(&files.completed).unwrap();
    let log = runner.join("localrunner-hook.log");
    for (text, verb) in [(&started, "acquire"), (&completed, "release")] {
        assert!(text.contains(&format!("'{}'", exe().display())), "{text}");
        assert!(
            text.contains(&format!("slot {verb} 'ci' --log '{}'", log.display())),
            "{text}"
        );
    }
    if cfg!(windows) {
        assert!(started.starts_with("& '"), "{started}");
        assert!(started.contains("exit $LASTEXITCODE"));
    } else {
        assert!(started.starts_with("#!/bin/sh\n'"), "{started}");
        assert!(started.contains("exit $?"));
    }
    assert_eq!(files, HookFiles::of(os, &runner));
    assert_eq!(files.started.parent(), Some(runner.join("hooks").as_path()));
}

#[test]
fn write_hooks_quotes_single_quotes_of_either_shell() {
    let dir = TempDir::new("hooks-apostrophe");
    let runner = dir.path().join("it's");
    std::fs::create_dir_all(&runner).unwrap();
    let unix = write_hooks(Os::Linux, &runner, Path::new("/opt/o'brien/lr"), "ci").unwrap();
    let text = std::fs::read_to_string(&unix.started).unwrap();
    assert!(
        text.starts_with("#!/bin/sh\n'/opt/o'\\''brien/lr' slot acquire"),
        "{text}"
    );
    let ps = write_hooks(Os::Windows, &runner, Path::new("C:\\o'brien\\lr.exe"), "ci").unwrap();
    assert!(ps.started.to_string_lossy().ends_with("job-started.ps1"));
    let text = std::fs::read_to_string(&ps.started).unwrap();
    assert!(
        text.starts_with("& 'C:\\o''brien\\lr.exe' slot acquire"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn write_hooks_makes_unix_scripts_executable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("hooks-exec");
    let files = write_hooks(Os::Linux, dir.path(), &exe(), "ci").unwrap();
    for path in [&files.started, &files.completed] {
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "{mode:o}");
    }
}

#[test]
fn write_env_keeps_other_lines_and_replaces_its_own() {
    let dir = TempDir::new("env-replace");
    let env = dir.path().join(".env");
    std::fs::write(
        &env,
        format!(
            "LANG=en_US.UTF-8\n{JOB_STARTED_VAR}=/old/started.sh\nPATH=/bin\n{JOB_COMPLETED_VAR}=/old/completed.sh\n# note\n"
        ),
    )
    .unwrap();
    let files = write_hooks(Os::Linux, dir.path(), &exe(), "ci").unwrap();
    assert_eq!(write_env(dir.path(), &files).unwrap(), EnvChange::Changed);
    assert_eq!(
        std::fs::read_to_string(&env).unwrap(),
        format!(
            "LANG=en_US.UTF-8\n{JOB_STARTED_VAR}={}\nPATH=/bin\n{JOB_COMPLETED_VAR}={}\n# note\n",
            files.started.display(),
            files.completed.display()
        )
    );
}

#[test]
fn write_env_creates_the_file_when_it_is_missing() {
    let dir = TempDir::new("env-create");
    let files = write_hooks(Os::Linux, dir.path(), &exe(), "ci").unwrap();
    assert_eq!(write_env(dir.path(), &files).unwrap(), EnvChange::Changed);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".env")).unwrap(),
        format!(
            "{JOB_STARTED_VAR}={}\n{JOB_COMPLETED_VAR}={}\n",
            files.started.display(),
            files.completed.display()
        )
    );
}

#[test]
fn write_env_twice_changes_nothing() {
    let dir = TempDir::new("env-twice");
    std::fs::write(dir.path().join(".env"), "LANG=C").unwrap();
    let files = write_hooks(Os::Linux, dir.path(), &exe(), "ci").unwrap();
    write_env(dir.path(), &files).unwrap();
    let first = std::fs::read_to_string(dir.path().join(".env")).unwrap();
    let again = write_hooks(Os::Linux, dir.path(), &exe(), "ci").unwrap();
    assert_eq!(again, files);
    assert_eq!(write_env(dir.path(), &again).unwrap(), EnvChange::Unchanged);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".env")).unwrap(),
        first
    );
}

#[test]
fn remove_env_deletes_a_file_that_only_held_our_lines() {
    let dir = TempDir::new("env-only-ours");
    let files = write_hooks(Os::Linux, dir.path(), &exe(), "ci").unwrap();
    write_env(dir.path(), &files).unwrap();
    assert_eq!(remove_env(dir.path()).unwrap(), EnvChange::Changed);
    assert!(!dir.path().join(".env").exists());
    assert_eq!(remove_env(dir.path()).unwrap(), EnvChange::Unchanged);
}

#[tokio::test]
async fn add_refuses_a_missing_directory() {
    let dir = TempDir::new("add-missing");
    let layout = layout(&dir);
    let missing = dir.path().join("nowhere");
    let out = add_with(
        &layout,
        &exe(),
        Os::current(),
        "ci",
        UnmanagedKindArg::Actions,
        Some(&missing),
        TTL,
    )
    .await;
    assert_ne!(out.code, 0);
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(out.stderr[0].contains("nowhere"), "{out:?}");
    let no_dir = add_with(
        &layout,
        &exe(),
        Os::current(),
        "ci",
        UnmanagedKindArg::Actions,
        None,
        TTL,
    )
    .await;
    assert_ne!(no_dir.code, 0);
    assert!(no_dir.stderr[0].contains("--dir"), "{no_dir:?}");
}

#[tokio::test]
async fn add_prints_the_restart_note_and_the_one_job_limit() {
    let dir = TempDir::new("add-notes");
    let layout = layout(&dir);
    let runner = spaced_runner_dir(&dir);
    let (out, msg) = added(&layout, &runner, UnmanagedKindArg::Actions).await;
    let hooks = runner.join("hooks");
    assert_eq!(
        out,
        Reported {
            code: 0,
            stdout: vec![
                format!(
                    "registered ci; hooks written to {}; restart the Actions runner so it reads .env",
                    hooks.display()
                ),
                "one Actions runner runs one job at a time; several Actions runners on this machine run one after another".into(),
            ],
            stderr: vec![],
        }
    );
    let HubToBroker::UnmanagedAdd(add) = msg else {
        panic!("{msg:?}")
    };
    assert_eq!(add.name, "ci");
    assert_eq!(add.kind, UnmanagedKind::Actions);
    assert_eq!(add.ttl_s, 6 * 3600);
    assert_eq!(add.dir, Some(runner.display().to_string()));
    let files = HookFiles::of(Os::current(), &runner);
    assert!(files.started.is_file() && files.completed.is_file());
    let env = std::fs::read_to_string(runner.join(".env")).unwrap();
    assert!(
        env.contains(JOB_STARTED_VAR) && env.contains(JOB_COMPLETED_VAR),
        "{env}"
    );
}

#[tokio::test]
async fn add_reports_a_refusal_of_the_broker_and_writes_nothing() {
    let dir = TempDir::new("add-refused");
    let layout = layout(&dir);
    let runner = spaced_runner_dir(&dir);
    let listener = broker(&layout).await;
    let refusal = lr_proto::ProtocolError {
        code: lr_proto::ProtocolErrorCode::NameTaken,
        message: "runner name ci belongs to a runner of the broker".into(),
        supported: None,
    };
    let exe = exe();
    let (out, _) = tokio::join!(
        add_with(
            &layout,
            &exe,
            Os::current(),
            "ci",
            UnmanagedKindArg::Actions,
            Some(&runner),
            TTL
        ),
        serve(&listener, BrokerToHub::Error(refusal))
    );
    assert_eq!(out.code, 1);
    assert!(out.stderr[0].contains("belongs to a runner"), "{out:?}");
    assert!(!runner.join("hooks").exists() && !runner.join(".env").exists());
}

#[tokio::test]
async fn remove_deletes_only_what_add_wrote() {
    let dir = TempDir::new("remove-own");
    let layout = layout(&dir);
    let runner = spaced_runner_dir(&dir);
    std::fs::write(runner.join(".env"), "LANG=C\n").unwrap();
    std::fs::write(runner.join("config.sh"), "mine").unwrap();
    std::fs::create_dir_all(runner.join("hooks")).unwrap();
    std::fs::write(runner.join("hooks").join("own.sh"), "mine").unwrap();
    let (added_out, _) = added(&layout, &runner, UnmanagedKindArg::Actions).await;
    assert_eq!(added_out.code, 0, "{added_out:?}");
    let listener = broker(&layout).await;
    let (out, msg) = tokio::join!(
        remove_with(&layout, Os::current(), "ci"),
        serve(&listener, done("ci", Some(&runner)))
    );
    assert_eq!(out.code, 0, "{out:?}");
    assert!(out.stdout[0].starts_with("removed ci"), "{out:?}");
    assert_eq!(
        msg,
        HubToBroker::UnmanagedRemove(lr_proto::UnmanagedRemove { name: "ci".into() })
    );
    let files = HookFiles::of(Os::current(), &runner);
    assert!(!files.started.exists() && !files.completed.exists());
    assert_eq!(
        std::fs::read_to_string(runner.join(".env")).unwrap(),
        "LANG=C\n"
    );
    assert_eq!(
        std::fs::read_to_string(runner.join("config.sh")).unwrap(),
        "mine"
    );
    assert_eq!(
        std::fs::read_to_string(runner.join("hooks").join("own.sh")).unwrap(),
        "mine"
    );
}

#[tokio::test]
async fn remove_without_a_stored_directory_touches_no_files() {
    let dir = TempDir::new("remove-no-dir");
    let layout = layout(&dir);
    let listener = broker(&layout).await;
    let (out, _) = tokio::join!(
        remove_with(&layout, Os::current(), "ci"),
        serve(&listener, done("ci", None))
    );
    assert_eq!(
        out,
        Reported {
            code: 0,
            stdout: vec!["removed ci".into()],
            stderr: vec![]
        }
    );
}
