//! `slot acquire` and `slot release`: the job hooks of an unmanaged runner (a GitHub Actions
//! runner the broker does not start).

use crate::paths::Layout;
use lr_abstractions::Clock;
use std::path::Path;
use std::time::Duration;

/// What a hook prints and its exit code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hooked {
    /// The exit code.
    pub code: i32,
    /// Lines for standard output.
    pub stdout: Vec<String>,
    /// Lines for standard error.
    pub stderr: Vec<String>,
}

impl Hooked {
    fn print(self) -> i32 {
        for line in &self.stdout {
            println!("{line}");
        }
        for line in &self.stderr {
            eprintln!("{line}");
        }
        self.code
    }
}

/// `slot acquire <name> [--max-wait] --log <file>` on the wall clock; the exit code.
pub async fn acquire(layout: &Layout, name: &str, max_wait: Option<Duration>, log: &Path) -> i32 {
    acquire_with(&lr_exec::SystemClock, layout, name, max_wait, log)
        .await
        .print()
}

/// `slot release <name> --log <file>` on the wall clock; the exit code, always 0.
pub async fn release(layout: &Layout, name: &str, log: &Path) -> i32 {
    release_with(&lr_exec::SystemClock, layout, name, log)
        .await
        .print()
}

/// `slot acquire` on `clock`.
pub async fn acquire_with(
    _clock: &dyn Clock,
    _layout: &Layout,
    _name: &str,
    _max_wait: Option<Duration>,
    _log: &Path,
) -> Hooked {
    Hooked {
        code: -1,
        ..Hooked::default()
    }
}

/// `slot release` on `clock`.
pub async fn release_with(_clock: &dyn Clock, _layout: &Layout, _name: &str, _log: &Path) -> Hooked {
    Hooked {
        code: -1,
        ..Hooked::default()
    }
}
