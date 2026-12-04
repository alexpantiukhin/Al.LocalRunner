//! `slot acquire` and `slot release`: the job hooks of an unmanaged runner (a GitHub Actions
//! runner the broker does not start). A hook never fails the job by accident: every outcome but
//! an exhausted `--max-wait` exits 0, and the reason of a failure is appended to the `--log`
//! file.

use crate::broker_local::{self, BrokerLink};
use crate::commands::args::SlotAction;
use crate::commands::timefmt::format_time;
use crate::paths::Layout;
use lr_abstractions::Clock;
use lr_core::Timestamp;
use lr_proto::{
    BrokerToHub, HubToBroker, SlotAcquire, SlotRelease, HEARTBEAT_INTERVAL_S,
    MISSED_HEARTBEATS_OFFLINE,
};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// How long `slot acquire` retries a lost broker after its last contact before it gives up.
pub const GIVE_UP: Duration = Duration::from_secs(60);
/// The first pause before a retry; each failed retry doubles it, up to [`BACKOFF_MAX`].
pub const BACKOFF_MIN: Duration = Duration::from_secs(1);
/// The longest pause between two retries.
pub const BACKOFF_MAX: Duration = Duration::from_secs(10);
/// How long a hook waits for the broker to answer its release.
pub const REPLY_WAIT: Duration = Duration::from_secs(10);

const SILENCE_S: u64 = HEARTBEAT_INTERVAL_S * MISSED_HEARTBEATS_OFFLINE as u64;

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

struct Hook<'a> {
    clock: &'a dyn Clock,
    log: &'a Path,
    what: &'static str,
    name: &'a str,
    out: Hooked,
}

impl<'a> Hook<'a> {
    fn new(clock: &'a dyn Clock, log: &'a Path, what: &'static str, name: &'a str) -> Hook<'a> {
        Hook {
            clock,
            log,
            what,
            name,
            out: Hooked::default(),
        }
    }

    /// Appends one line to the hook log. The log is the record of refusals only: a hook writes to
    /// it when it goes on without a slot, cannot reach the broker or fails to release; a slot that
    /// is granted or released leaves it untouched. `doctor` relies on this.
    fn note(&mut self, reason: &str) {
        let line = format!(
            "{} slot {} {}: {reason}",
            format_time(self.clock.now()),
            self.what,
            self.name
        );
        if let Err(e) = append(self.log, &line) {
            self.out
                .stderr
                .push(format!("{}: {e}; {line}", self.log.display()));
        }
    }

    fn end(mut self, code: i32) -> Hooked {
        self.out.code = code;
        self.out
    }
}

fn append(log: &Path, line: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?;
    writeln!(file, "{line}")
}

fn later(t: Timestamp, by: Duration) -> Timestamp {
    Timestamp(t.0.saturating_add(u64::try_from(by.as_millis()).unwrap_or(u64::MAX)))
}

fn since(now: Timestamp, earlier: Timestamp) -> Duration {
    Duration::from_millis(now.millis_since(earlier))
}

fn duration_text(d: Duration) -> String {
    match d.as_secs() {
        s if s > 0 && s % 3600 == 0 => format!("{}h", s / 3600),
        s if s > 0 && s % 60 == 0 => format!("{}m", s / 60),
        s => format!("{s}s"),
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

/// A `slot` hook whose installation could not be resolved: the reason goes to its log and the
/// job starts at once (exit 0).
pub fn without_layout(action: &SlotAction, error: &str) -> i32 {
    let clock = lr_exec::SystemClock;
    let (what, name, log) = match action {
        SlotAction::Acquire { name, log, .. } => ("acquire", name, log),
        SlotAction::Release { name, log } => ("release", name, log),
    };
    let mut hook = Hook::new(&clock, log, what, name);
    hook.note(&format!(
        "the installation cannot be found: {error}; the job goes on without a slot"
    ));
    hook.end(0).print()
}

enum Waited {
    Granted(Timestamp),
    Denied(String),
    TimedOut,
    Lost(String),
}

enum Retry {
    GaveUp(String),
    TimedOut,
}

/// `slot acquire` on `clock`: waits for `SlotGranted` (exit 0, prints the expiry); a broker
/// that cannot be reached at first or that denies the slot ends it with exit 0 and a log line;
/// a lost connection is retried with a growing pause and given up 60 s after the last contact
/// (exit 0, a log line); an exhausted `max_wait` withdraws the request and exits 1.
pub async fn acquire_with(
    clock: &dyn Clock,
    layout: &Layout,
    name: &str,
    max_wait: Option<Duration>,
    log: &Path,
) -> Hooked {
    let mut hook = Hook::new(clock, log, "acquire", name);
    let deadline = max_wait.map(|w| later(clock.now(), w));
    let first = match deadline {
        Some(at) => tokio::select! {
            r = broker_local::open(layout) => Some(r),
            _ = clock.sleep_until(at) => None,
        },
        None => Some(broker_local::open(layout).await),
    };
    let mut link = match first {
        Some(Ok(link)) if deadline.is_some_and(|at| clock.now() >= at) => {
            link.close().await;
            return exhausted(hook, max_wait);
        }
        Some(Ok(link)) => link,
        Some(Err(e)) => {
            hook.note(&format!(
                "the broker cannot be reached: {e}; the job starts without a slot"
            ));
            return hook.end(0);
        }
        None => return exhausted(hook, max_wait),
    };
    let mut contact = clock.now();
    loop {
        let lost = match wait_on(clock, &mut link, name, deadline, &mut contact).await {
            Waited::Granted(until) => {
                link.close().await;
                hook.out
                    .stdout
                    .push(format!("slot granted until {}", format_time(until)));
                return hook.end(0);
            }
            Waited::Denied(message) => {
                link.close().await;
                hook.note(&format!(
                    "the broker denied the slot: {message}; the job starts without a slot"
                ));
                return hook.end(0);
            }
            Waited::TimedOut => {
                withdraw(clock, link, name).await;
                return exhausted(hook, max_wait);
            }
            Waited::Lost(why) => why,
        };
        link.close().await;
        link = match reconnect(clock, layout, deadline, contact, lost).await {
            Ok(link) => {
                contact = clock.now();
                link
            }
            Err(Retry::GaveUp(why)) => {
                hook.note(&format!(
                    "no contact with the broker for {} s ({why}); the job starts without a slot",
                    GIVE_UP.as_secs()
                ));
                return hook.end(0);
            }
            Err(Retry::TimedOut) => return exhausted(hook, max_wait),
        };
    }
}

fn exhausted(mut hook: Hook<'_>, max_wait: Option<Duration>) -> Hooked {
    let text = format!(
        "no slot within {}: the pool stays busy",
        duration_text(max_wait.unwrap_or_default())
    );
    hook.note(&text);
    hook.out.stderr.push(text);
    hook.end(1)
}

async fn wait_on(
    clock: &dyn Clock,
    link: &mut BrokerLink,
    name: &str,
    deadline: Option<Timestamp>,
    contact: &mut Timestamp,
) -> Waited {
    let ask = HubToBroker::SlotAcquire(SlotAcquire { name: name.into() });
    if let Err(e) = link.send(&ask).await {
        return Waited::Lost(e);
    }
    let mut beat = clock.now().plus_secs(HEARTBEAT_INTERVAL_S);
    loop {
        enum Step {
            Got(Result<BrokerToHub, String>),
            Beat,
            Silent,
            Expired,
        }
        let silent_at = contact.plus_secs(SILENCE_S);
        let expired = async {
            match deadline {
                Some(at) => clock.sleep_until(at).await,
                None => std::future::pending::<()>().await,
            }
        };
        let step = tokio::select! {
            m = link.recv() => Step::Got(m),
            _ = clock.sleep_until(beat) => Step::Beat,
            _ = clock.sleep_until(silent_at) => Step::Silent,
            _ = expired => Step::Expired,
        };
        match step {
            Step::Got(Ok(BrokerToHub::SlotGranted(g))) if g.name == name => {
                return Waited::Granted(g.expires_at)
            }
            Step::Got(Ok(BrokerToHub::SlotDenied(d))) if d.name == name => {
                return Waited::Denied(d.message)
            }
            Step::Got(Ok(_)) => *contact = clock.now(),
            Step::Got(Err(e)) => return Waited::Lost(e),
            Step::Beat => {
                beat = beat.plus_secs(HEARTBEAT_INTERVAL_S);
                if let Err(e) = link.send(&HubToBroker::Heartbeat).await {
                    return Waited::Lost(e);
                }
            }
            Step::Silent => {
                return Waited::Lost(format!("the broker was silent for {SILENCE_S} s"))
            }
            Step::Expired => return Waited::TimedOut,
        }
    }
}

async fn reconnect(
    clock: &dyn Clock,
    layout: &Layout,
    deadline: Option<Timestamp>,
    contact: Timestamp,
    mut why: String,
) -> Result<BrokerLink, Retry> {
    let mut backoff = BACKOFF_MIN;
    loop {
        let left = budget(clock.now(), deadline, contact, &why)?;
        clock.sleep(backoff.min(left)).await;
        let left = budget(clock.now(), deadline, contact, &why)?;
        let attempt = tokio::select! {
            r = broker_local::open(layout) => Some(r),
            _ = clock.sleep(left) => None,
        };
        match attempt {
            Some(Ok(link)) => {
                return match budget(clock.now(), deadline, contact, &why) {
                    Ok(_) => Ok(link),
                    Err(expired) => {
                        link.close().await;
                        Err(expired)
                    }
                }
            }
            Some(Err(e)) => why = e,
            None => why = "the broker did not answer the hello".to_string(),
        }
        backoff = backoff.saturating_mul(2).min(BACKOFF_MAX);
    }
}

fn budget(
    now: Timestamp,
    deadline: Option<Timestamp>,
    contact: Timestamp,
    why: &str,
) -> Result<Duration, Retry> {
    if deadline.is_some_and(|at| now >= at) {
        return Err(Retry::TimedOut);
    }
    let quiet = since(now, contact);
    if quiet >= GIVE_UP {
        return Err(Retry::GaveUp(why.to_string()));
    }
    let left = GIVE_UP - quiet;
    Ok(deadline.map_or(left, |at| left.min(since(at, now))))
}

async fn withdraw(clock: &dyn Clock, mut link: BrokerLink, name: &str) {
    let release = HubToBroker::SlotRelease(SlotRelease { name: name.into() });
    if link.send(&release).await.is_ok() {
        let until = later(clock.now(), REPLY_WAIT);
        loop {
            let answer = tokio::select! {
                m = link.recv() => m,
                _ = clock.sleep_until(until) => break,
            };
            match answer {
                Ok(BrokerToHub::SlotReleased(r)) if r.name == name => break,
                Ok(_) => continue,
                Err(_) => break,
            }
        }
    }
    link.close().await;
}

/// `slot release` on `clock`: sends `SlotRelease` and waits up to [`REPLY_WAIT`] for the
/// answer; prints nothing and exits 0 whatever happens, a failure is written to the log (an
/// unreleased slot is taken back when its TTL ends).
pub async fn release_with(clock: &dyn Clock, layout: &Layout, name: &str, log: &Path) -> Hooked {
    let mut hook = Hook::new(clock, log, "release", name);
    let mut link = match broker_local::open(layout).await {
        Ok(link) => link,
        Err(e) => {
            hook.note(&format!(
                "the broker cannot be reached: {e}; a held slot is taken back when its TTL ends"
            ));
            return hook.end(0);
        }
    };
    let release = HubToBroker::SlotRelease(SlotRelease { name: name.into() });
    if let Err(e) = link.send(&release).await {
        hook.note(&format!(
            "the release was not sent: {e}; a held slot is taken back when its TTL ends"
        ));
        link.close().await;
        return hook.end(0);
    }
    let until = later(clock.now(), REPLY_WAIT);
    loop {
        let answer = tokio::select! {
            m = link.recv() => Some(m),
            _ = clock.sleep_until(until) => None,
        };
        match answer {
            Some(Ok(BrokerToHub::SlotReleased(r))) if r.name == name => break,
            Some(Ok(BrokerToHub::SlotDenied(d))) if d.name == name => {
                hook.note(&format!(
                    "the broker did not release the slot: {}",
                    d.message
                ));
                break;
            }
            Some(Ok(_)) => continue,
            Some(Err(e)) => {
                hook.note(&format!(
                    "the connection was lost before the broker answered: {e}; a held slot is taken back when its TTL ends"
                ));
                break;
            }
            None => {
                hook.note(&format!(
                    "the broker did not answer within {} s; a held slot is taken back when its TTL ends",
                    REPLY_WAIT.as_secs()
                ));
                break;
            }
        }
    }
    link.close().await;
    hook.end(0)
}
