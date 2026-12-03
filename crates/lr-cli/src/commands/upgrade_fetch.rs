//! `upgrade` run from the installed binary: fetch (or take from disk) a release, verify it, and
//! hand the rest to the downloaded binary, which replaces this one.

use super::args::UpgradeArgs;
use crate::paths::Layout;
use crate::release::{fetch_release_with, from_offline, latest_version, Fetch};
use std::path::{Path, PathBuf};

/// Runs the downloaded binary with an argument list and returns its exit code.
pub type Spawn<'a> = dyn Fn(&Path, &[String]) -> Result<i32, String> + 'a;

const REPORT_EVERY: u64 = 8 * 1024 * 1024;

/// Decides which progress lines of a download are printed: one for every 8 MB and one when the
/// file is complete, so a long download is never silent and a short one is not noisy.
#[derive(Debug, Default)]
pub struct Progress {
    reported: u64,
}

impl Progress {
    /// The line for `done` bytes of `name` (`total` when the server told it), if one is due.
    pub fn observe(&mut self, name: &str, done: u64, total: Option<u64>) -> Option<String> {
        let finished = total == Some(done);
        if done < self.reported {
            self.reported = 0;
        }
        if !finished && done - self.reported < REPORT_EVERY {
            return None;
        }
        self.reported = done;
        let mb = |n: u64| n.div_ceil(1024 * 1024);
        Some(match total {
            Some(total) => format!("  {name}: {} of {} MB", mb(done), mb(total)),
            None => format!("  {name}: {} MB", mb(done)),
        })
    }
}

/// What `--compose` does with its files and why a release is fetched for it; empty without files.
pub fn compose_note(files: &[PathBuf]) -> String {
    if files.is_empty() {
        return String::new();
    }
    let list: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    format!(
        "  --compose edits the image tag in place in {}; the release is downloaded and verified first because the new binary does the work",
        list.join(", ")
    )
}

/// Whether `exe` is the file installed at `installed`.
pub fn is_installed(exe: &Path, installed: &Path) -> bool {
    matches!((exe.canonicalize(), installed.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// The command line the downloaded binary gets: this installation's directories, then `upgrade`
/// with the flags of this call except `--version` and `--offline`, which only this side needs.
pub fn relaunch_args(layout: &Layout, args: &UpgradeArgs) -> Vec<String> {
    let mut out = vec![
        "--state-dir".to_string(),
        layout.root.display().to_string(),
        "--config-dir".to_string(),
        layout.config.display().to_string(),
    ];
    if args.no_elevate {
        out.push("--no-elevate".to_string());
    }
    out.push("upgrade".to_string());
    if let Some(dir) = &args.dir {
        out.extend(["--dir".to_string(), dir.display().to_string()]);
    }
    for (on, flag) in [
        (args.yes, "--yes"),
        (args.cancel, "--cancel"),
        (args.allow_elevated, "--allow-elevated"),
        (args.dry_run, "--dry-run"),
    ] {
        if on {
            out.push(flag.to_string());
        }
    }
    for file in &args.compose {
        out.extend(["--compose".to_string(), file.display().to_string()]);
    }
    if let Some(limit) = args.wait_timeout {
        out.extend([
            "--wait-timeout".to_string(),
            format!("{}s", limit.as_secs()),
        ]);
    }
    out
}

fn scratch_dir() -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("lr-upgrade-{}-{nanos}", std::process::id()));
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        builder
    };
    #[cfg(not(unix))]
    let builder = std::fs::DirBuilder::new();
    builder
        .create(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// Gets and verifies the release the flags ask for, runs the downloaded binary through `spawn`
/// with [`relaunch_args`] and returns its exit code. Nothing is started for a release that does
/// not verify; the downloaded files are removed afterwards.
pub fn fetch_and_relaunch(
    layout: &Layout,
    args: &UpgradeArgs,
    fetch: &dyn Fetch,
    keys: &[String],
    spawn: &Spawn,
) -> Result<i32, String> {
    let dir = scratch_dir()?;
    let run = || {
        let binary = match &args.offline {
            Some(source) => {
                println!("verifying {}", source.display());
                let binary = from_offline(keys, source, &dir)?;
                println!("the signature and the SHA-256 match");
                binary
            }
            None => {
                let version = match &args.version {
                    Some(v) => v.trim_start_matches('v').to_string(),
                    None => latest_version(fetch)?,
                };
                if version == env!("CARGO_PKG_VERSION") {
                    println!("{version} is installed: nothing to download");
                    this_binary_copy(&dir)?
                } else {
                    println!("downloading {version}");
                    let note = compose_note(&args.compose);
                    if !note.is_empty() {
                        println!("{note}");
                    }
                    let mut progress = Progress::default();
                    let binary = fetch_release_with(
                        fetch,
                        keys,
                        &version,
                        &dir,
                        &mut |name, done, total| {
                            if let Some(line) = progress.observe(name, done, total) {
                                println!("{line}");
                            }
                        },
                    )?;
                    println!("the signature and the SHA-256 match");
                    binary
                }
            }
        };
        spawn(&binary, &relaunch_args(layout, args))
    };
    let result = run();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// A copy of this binary in `dir`, which stands for the release when the release is the version
/// installed: the copy is not the installed file, so it does the work and may replace it.
fn this_binary_copy(dir: &Path) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this binary: {e}"))?;
    let name = exe.file_name().ok_or("this binary has no file name")?;
    let copy = dir.join(name);
    std::fs::copy(&exe, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
    Ok(copy)
}

/// Runs `binary` with `argv` on this terminal and returns its exit code.
pub fn spawn_inherited(binary: &Path, argv: &[String]) -> Result<i32, String> {
    std::process::Command::new(binary)
        .args(argv)
        .status()
        .map(|s| s.code().unwrap_or(1))
        .map_err(|e| format!("{}: {e}", binary.display()))
}
