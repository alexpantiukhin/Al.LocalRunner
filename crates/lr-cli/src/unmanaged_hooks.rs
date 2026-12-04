//! The files `unmanaged add` writes for a GitHub Actions runner: two hook scripts that call this
//! binary, and the two lines of the runner's `.env` that point the runner at them.

use crate::os_service::Os;
use std::io;
use std::path::{Path, PathBuf};

/// The `.env` variable of the script the runner runs before a job.
pub const JOB_STARTED_VAR: &str = "ACTIONS_RUNNER_HOOK_JOB_STARTED";
/// The `.env` variable of the script the runner runs after a job.
pub const JOB_COMPLETED_VAR: &str = "ACTIONS_RUNNER_HOOK_JOB_COMPLETED";

/// The files of one registration under the runner directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookFiles {
    /// The script that takes the slot before a job.
    pub started: PathBuf,
    /// The script that gives the slot back after a job.
    pub completed: PathBuf,
    /// The file the hooks append the reason of a failure to.
    pub log: PathBuf,
}

/// What a write or a removal did to the `.env` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvChange {
    /// The file already said what it should.
    Unchanged,
    /// The file was written or changed.
    Changed,
}

impl HookFiles {
    /// The paths of the hook files of `dir` for `os`.
    pub fn of(os: Os, dir: &Path) -> HookFiles {
        let ext = if os == Os::Windows { "ps1" } else { "sh" };
        let hooks = dir.join("hooks");
        HookFiles {
            started: hooks.join(format!("job-started.{ext}")),
            completed: hooks.join(format!("job-completed.{ext}")),
            log: dir.join("localrunner-hook.log"),
        }
    }
}

fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn ps_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn script(os: Os, exe: &Path, verb: &str, name: &str, log: &Path) -> String {
    let (exe, log, name) = (exe.display().to_string(), log.display().to_string(), name);
    if os == Os::Windows {
        format!(
            "& {} slot {verb} {} --log {}\r\nexit $LASTEXITCODE\r\n",
            ps_quote(&exe),
            ps_quote(name),
            ps_quote(&log)
        )
    } else {
        format!(
            "#!/bin/sh\n{} slot {verb} {} --log {}\nexit $?\n",
            sh_quote(&exe),
            sh_quote(name),
            sh_quote(&log)
        )
    }
}

fn put(path: &Path, text: &str, executable: bool) -> io::Result<()> {
    std::fs::write(path, text)?;
    if executable {
        make_executable(path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Writes `<dir>/hooks/job-started` and `job-completed` (`.sh` or `.ps1`): each runs `exe slot
/// acquire|release <name> --log <dir>/localrunner-hook.log` and ends with the exit code of that
/// command. Writing twice leaves the same files.
pub fn write_hooks(os: Os, dir: &Path, exe: &Path, name: &str) -> io::Result<HookFiles> {
    let files = HookFiles::of(os, dir);
    if let Some(parent) = files.started.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let unix = os != Os::Windows;
    put(
        &files.started,
        &script(os, exe, "acquire", name, &files.log),
        unix,
    )?;
    put(
        &files.completed,
        &script(os, exe, "release", name, &files.log),
        unix,
    )?;
    Ok(files)
}

fn key_of(line: &str) -> &str {
    line.split_once('=').map_or("", |(key, _)| key.trim())
}

fn is_ours(line: &str) -> bool {
    matches!(key_of(line), JOB_STARTED_VAR | JOB_COMPLETED_VAR)
}

fn read_env(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Sets the two hook variables in `<dir>/.env`: a line of either name is replaced where it
/// stands (a repeated one is dropped), a missing one is appended, every other line stays.
pub fn write_env(dir: &Path, files: &HookFiles) -> io::Result<EnvChange> {
    let path = dir.join(".env");
    let old = read_env(&path)?;
    let text = old.clone().unwrap_or_default();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let wanted = [
        (JOB_STARTED_VAR, files.started.display().to_string()),
        (JOB_COMPLETED_VAR, files.completed.display().to_string()),
    ];
    let mut lines: Vec<String> = Vec::new();
    let mut placed = [false; 2];
    for line in text.lines() {
        if !is_ours(line) {
            lines.push(line.to_string());
            continue;
        }
        let key = key_of(line);
        let at = wanted.iter().position(|(k, _)| *k == key).unwrap_or(0);
        if !placed[at] {
            placed[at] = true;
            lines.push(format!("{}={}", wanted[at].0, wanted[at].1));
        }
    }
    for (at, (key, value)) in wanted.iter().enumerate() {
        if !placed[at] {
            lines.push(format!("{key}={value}"));
        }
    }
    let new = lines.join(eol) + eol;
    if old.as_deref() == Some(new.as_str()) {
        return Ok(EnvChange::Unchanged);
    }
    std::fs::write(&path, new)?;
    Ok(EnvChange::Changed)
}

/// Removes the two hook variables from `<dir>/.env`, keeps every other line and deletes the
/// file when nothing else is left in it.
pub fn remove_env(dir: &Path) -> io::Result<EnvChange> {
    let path = dir.join(".env");
    let Some(text) = read_env(&path)? else {
        return Ok(EnvChange::Unchanged);
    };
    if !text.lines().any(is_ours) {
        return Ok(EnvChange::Unchanged);
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let kept: Vec<&str> = text.lines().filter(|l| !is_ours(l)).collect();
    if kept.iter().all(|l| l.trim().is_empty()) {
        std::fs::remove_file(&path)?;
    } else {
        std::fs::write(&path, kept.join(eol) + eol)?;
    }
    Ok(EnvChange::Changed)
}

/// Deletes the two hook scripts of `dir` and then `hooks` itself when it is empty; a file that
/// is not there is not an error.
pub fn remove_hooks(os: Os, dir: &Path) -> io::Result<()> {
    let files = HookFiles::of(os, dir);
    for path in [&files.started, &files.completed] {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    if let Some(parent) = files.started.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}
