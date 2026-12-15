//! A sign of life for a command that runs longer than a second: a line on stderr after the
//! first second and then every few seconds, flushed at once so that a pipe or an ssh command
//! without a terminal shows it as it happens. stdout (the answer, `--json`) is left alone.

use std::future::Future;
use std::io::Write;
use std::time::Duration;

/// How long a command works before its first line.
pub const FIRST_AFTER: Duration = Duration::from_secs(1);

/// The pause between the lines that follow the first.
pub const EVERY: Duration = Duration::from_secs(5);

/// The line for `command` that has worked for `elapsed`.
pub fn still_working(command: &str, elapsed: Duration) -> String {
    format!("{command}: still working ({} s)", elapsed.as_secs())
}

/// Runs `work` and hands `say` a line after [`FIRST_AFTER`] and then every [`EVERY`] until it
/// ends.
pub async fn with_progress<T>(
    command: &str,
    work: impl Future<Output = T>,
    say: &mut dyn FnMut(&str),
) -> T {
    tokio::pin!(work);
    let start = tokio::time::Instant::now();
    let mut next = FIRST_AFTER;
    loop {
        tokio::select! {
            out = &mut work => return out,
            _ = tokio::time::sleep_until(start + next) => {
                say(&still_working(command, start.elapsed()));
                next += EVERY;
            }
        }
    }
}

/// [`with_progress`] with the lines on stderr.
pub async fn on_stderr<T>(command: &str, work: impl Future<Output = T>) -> T {
    with_progress(command, work, &mut |line| {
        let mut err = std::io::stderr();
        let _ = writeln!(err, "{line}");
        let _ = err.flush();
    })
    .await
}
