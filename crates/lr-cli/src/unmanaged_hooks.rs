//! The files `unmanaged add` writes for a GitHub Actions runner: two hook scripts that call this
//! binary, and the two lines of the runner's `.env` that point the runner at them.

use crate::os_service::Os;
use std::io;
use std::path::{Path, PathBuf};

/// The `.env` variable of the script the runner runs before a job.
pub const JOB_STARTED_VAR: &str = "ACTIONS_RUNNER_HOOK_JOB_STARTED";
/// The `.env` variable of the script the runner runs after a job.
pub const JOB_COMPLETED_VAR: &str = "ACTIONS_RUNNER_HOOK_JOB_COMPLETED";

const MARKER: &str = "# localrunner unmanaged hook ";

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

/// `text` as one word of a command line of `os`: single-quoted for sh or PowerShell.
pub fn quote(os: Os, text: &str) -> String {
    if os == Os::Windows {
        ps_quote(text)
    } else {
        sh_quote(text)
    }
}

fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn ps_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// How long the `job-started` hook waits for the slot when `unmanaged add` was given no
/// `--max-wait`: a wait counts against the `timeout-minutes` of the GitHub job, so it has a
/// bound; the job limit needs a margin above it.
pub const DEFAULT_MAX_WAIT: std::time::Duration = std::time::Duration::from_secs(3600);

/// The state and configuration directories the hooks are told to use: the global flags the
/// registration was made with, so that the hooks talk to the broker it was registered in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookFlags {
    /// `--state-dir` of the registration.
    pub state_dir: Option<PathBuf>,
    /// `--config-dir` of the registration.
    pub config_dir: Option<PathBuf>,
    /// `--max-wait` of the acquire hook (`job-started`); none, the hook is written with
    /// [`DEFAULT_MAX_WAIT`].
    pub max_wait: Option<std::time::Duration>,
}

impl HookFlags {
    /// The flags of an `unmanaged add`: the flags it was given and, when no `--state-dir` was
    /// given but `env_state` (LOCALRUNNER_STATE_DIR) made the state directory, that resolved
    /// directory too, since the environment of the Actions runner is not this one; not when it is
    /// `default_root`, which the hooks use anyway.
    pub fn resolved(
        layout: &crate::paths::Layout,
        state_flag: Option<PathBuf>,
        config_flag: Option<PathBuf>,
        env_state: Option<&std::ffi::OsStr>,
        default_root: Option<&Path>,
    ) -> HookFlags {
        let from_env =
            env_state.is_some_and(|v| !v.is_empty()) && default_root != Some(layout.root.as_path());
        HookFlags {
            state_dir: state_flag.or_else(|| from_env.then(|| layout.root.clone())),
            config_dir: config_flag,
            max_wait: None,
        }
    }

    /// The flags as words of a command line of `os`, each with a leading space and its path
    /// quoted the way the hook scripts quote it; empty when none is set.
    pub fn quoted(&self, os: Os) -> String {
        self.words(if os == Os::Windows {
            ps_quote
        } else {
            sh_quote
        })
    }

    fn words(&self, quote: fn(&str) -> String) -> String {
        [
            ("--state-dir", &self.state_dir),
            ("--config-dir", &self.config_dir),
        ]
        .iter()
        .filter_map(|(flag, dir)| {
            dir.as_ref()
                .map(|d| format!(" {flag} {}", quote(&d.display().to_string())))
        })
        .collect()
    }
}

fn script(os: Os, exe: &Path, flags: &HookFlags, verb: &str, name: &str, log: &Path) -> String {
    let (exe, log, name) = (exe.display().to_string(), log.display().to_string(), name);
    let wait = match (verb, flags.max_wait) {
        ("acquire", w) => format!(" --max-wait {}s", w.unwrap_or(DEFAULT_MAX_WAIT).as_secs()),
        _ => String::new(),
    };
    if os == Os::Windows {
        format!(
            "{MARKER}{name}\r\n& {}{} slot {verb} {}{wait} --log {}\r\nexit $LASTEXITCODE\r\n",
            ps_quote(&exe),
            flags.words(ps_quote),
            ps_quote(name),
            ps_quote(&log)
        )
    } else {
        format!(
            "#!/bin/sh\n{MARKER}{name}\n{}{} slot {verb} {}{wait} --log {}\nexit $?\n",
            sh_quote(&exe),
            flags.words(sh_quote),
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
/// command; the first lines are a marker naming runner `name`. A file that exists without the
/// marker is not overwritten (see [`check_hooks`]). Writing twice leaves the same files.
pub fn write_hooks(os: Os, dir: &Path, exe: &Path, name: &str) -> io::Result<HookFiles> {
    write_hooks_with(os, dir, exe, name, &HookFlags::default())
}

/// [`write_hooks`] with `flags` placed before `slot` in the commands of the scripts; none given,
/// the scripts are as `write_hooks` writes them.
pub fn write_hooks_with(
    os: Os,
    dir: &Path,
    exe: &Path,
    name: &str,
    flags: &HookFlags,
) -> io::Result<HookFiles> {
    check_hooks(os, dir, name)?;
    let files = HookFiles::of(os, dir);
    if let Some(parent) = files.started.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let unix = os != Os::Windows;
    put(
        &files.started,
        &script(os, exe, flags, "acquire", name, &files.log),
        unix,
    )?;
    put(
        &files.completed,
        &script(os, exe, flags, "release", name, &files.log),
        unix,
    )?;
    Ok(files)
}

fn key_of(line: &[u8]) -> &[u8] {
    let key = line.split(|b| *b == b'=').next().unwrap_or_default();
    if key.len() == line.len() {
        return &[];
    }
    key.trim_ascii()
}

fn our_var(line: &[u8]) -> Option<usize> {
    let key = key_of(line);
    [JOB_STARTED_VAR, JOB_COMPLETED_VAR]
        .iter()
        .position(|var| var.as_bytes() == key)
}

fn body(segment: &[u8]) -> (&[u8], &[u8]) {
    let end = segment.len();
    let cut = if segment.ends_with(b"\r\n") {
        end - 2
    } else if segment.ends_with(b"\n") {
        end - 1
    } else {
        end
    };
    segment.split_at(cut)
}

fn read_env(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Sets the two hook variables in `<dir>/.env` and keeps every other byte: a line of either
/// name is replaced where it stands (all copies of a repeated one become the first), a missing
/// one is appended with the line ending the file uses (CRLF when it has one, else LF) after the
/// last line is terminated.
pub fn write_env(dir: &Path, files: &HookFiles) -> io::Result<EnvChange> {
    let path = dir.join(".env");
    let old = read_env(&path)?;
    let text = old.clone().unwrap_or_default();
    let eol: &[u8] = if text.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let wanted = [
        format!("{JOB_STARTED_VAR}={}", files.started.display()),
        format!("{JOB_COMPLETED_VAR}={}", files.completed.display()),
    ];
    let mut out: Vec<u8> = Vec::with_capacity(text.len());
    let mut placed = [false; 2];
    for segment in text.split_inclusive(|b| *b == b'\n') {
        let (line, ending) = body(segment);
        match our_var(line) {
            None => out.extend_from_slice(segment),
            Some(at) if !placed[at] => {
                placed[at] = true;
                out.extend_from_slice(wanted[at].as_bytes());
                out.extend_from_slice(ending);
            }
            Some(_) => {}
        }
    }
    for (at, line) in wanted.iter().enumerate() {
        if placed[at] {
            continue;
        }
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(line.as_bytes());
        out.extend_from_slice(eol);
    }
    if old.as_deref() == Some(out.as_slice()) {
        return Ok(EnvChange::Unchanged);
    }
    std::fs::write(&path, out)?;
    Ok(EnvChange::Changed)
}

/// Whether `<dir>/.env` has a line for each of the two hook variables.
pub fn env_sets_both_hooks(dir: &Path) -> bool {
    let Ok(Some(text)) = read_env(&dir.join(".env")) else {
        return false;
    };
    let mut seen = [false; 2];
    for segment in text.split_inclusive(|b| *b == b'\n') {
        if let Some(at) = our_var(body(segment).0) {
            seen[at] = true;
        }
    }
    seen == [true, true]
}

/// Removes from `<dir>/.env` the lines of the two hook variables whose value is the path of the
/// matching file of `files` (what `unmanaged add` wrote) and keeps every other byte, the file
/// even when it ends up empty. The answer lists the lines of those variables that point
/// elsewhere and were left (`NAME=value`).
pub fn remove_env(dir: &Path, files: &HookFiles) -> io::Result<(EnvChange, Vec<String>)> {
    let path = dir.join(".env");
    let Some(text) = read_env(&path)? else {
        return Ok((EnvChange::Unchanged, Vec::new()));
    };
    let ours = [
        files.started.display().to_string(),
        files.completed.display().to_string(),
    ];
    let mut out: Vec<u8> = Vec::with_capacity(text.len());
    let mut left = Vec::new();
    for segment in text.split_inclusive(|b| *b == b'\n') {
        let line = body(segment).0;
        let Some(at) = our_var(line) else {
            out.extend_from_slice(segment);
            continue;
        };
        let value = line
            .split(|b| *b == b'=')
            .skip(1)
            .collect::<Vec<_>>()
            .join(&b'=');
        if value.trim_ascii() != ours[at].as_bytes() {
            left.push(String::from_utf8_lossy(line).trim().to_string());
            out.extend_from_slice(segment);
        }
    }
    if out == text {
        return Ok((EnvChange::Unchanged, left));
    }
    std::fs::write(&path, out)?;
    Ok((EnvChange::Changed, left))
}

enum Owner {
    Absent,
    Runner(String),
    Foreign,
}

fn owner_of(path: &Path) -> io::Result<Owner> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Owner::Absent),
        Err(e) => return Err(e),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    let mut first = lines.next().unwrap_or_default();
    if first.starts_with("#!") {
        first = lines.next().unwrap_or_default();
    }
    Ok(match first.strip_prefix(MARKER) {
        Some(name) => Owner::Runner(name.to_string()),
        None => Owner::Foreign,
    })
}

/// Fails, writing nothing, when a hook file of `dir` exists and was not written by
/// `unmanaged add` (it has no marker line), or was written for another runner than `name`.
pub fn check_hooks(os: Os, dir: &Path, name: &str) -> io::Result<()> {
    let files = HookFiles::of(os, dir);
    for path in [&files.started, &files.completed] {
        match owner_of(path)? {
            Owner::Foreign => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "{} exists and is not written by localrunner; nothing is written",
                        path.display()
                    ),
                ))
            }
            Owner::Runner(other) if other != name => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "{} belongs to unmanaged runner {other}, which uses this directory; one Actions runner directory serves one registration: remove {other} first (localrunner unmanaged remove {other}); nothing is written",
                        path.display()
                    ),
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

/// What `remove_hooks` did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HooksRemoval {
    /// The hook files it deleted.
    pub removed: Vec<PathBuf>,
    /// The hook files it left, each with the reason.
    pub left: Vec<(PathBuf, String)>,
}

/// Deletes the hook scripts of `dir` that carry the marker of runner `name`, leaves any other
/// file alone (and says which and why), and then `hooks` itself when it is empty; a file that
/// is not there is not an error. A file that cannot be read or deleted stops it: the error comes
/// with what was removed and left before it.
pub fn remove_hooks(
    os: Os,
    dir: &Path,
    name: &str,
) -> Result<HooksRemoval, (HooksRemoval, io::Error)> {
    let files = HookFiles::of(os, dir);
    let mut done = HooksRemoval::default();
    for path in [&files.started, &files.completed] {
        let owner = match owner_of(path) {
            Ok(owner) => owner,
            Err(e) => return Err((done, with_path(path, e))),
        };
        match owner {
            Owner::Absent => {}
            Owner::Runner(owner) if owner == name => match std::fs::remove_file(path) {
                Ok(()) => done.removed.push(path.clone()),
                Err(e) => return Err((done, with_path(path, e))),
            },
            Owner::Runner(owner) => done.left.push((
                path.clone(),
                format!("it belongs to unmanaged runner {owner}"),
            )),
            Owner::Foreign => done.left.push((
                path.clone(),
                "it was not written by localrunner".to_string(),
            )),
        }
    }
    if let Some(parent) = files.started.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(done)
}

fn with_path(path: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}
