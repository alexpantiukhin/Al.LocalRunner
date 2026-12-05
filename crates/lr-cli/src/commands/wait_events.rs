//! The lines `wait` prints to standard error while an order is queued or running: the reason
//! it waits and one line per change, taken from the event stream of the hub, so a monitor or an
//! agent sees progress without polling `status`.

use super::jobs::hub;
use super::read_cmd::explain;
use crate::paths::Layout;
use lr_core::{JobId, StepState};
use lr_proto::{CliReply, CliRequest, QueueEvent, ReasonCode, RejectReason};
use std::io::Write;

/// The line for `event` when it concerns `job`: it started, a step started, it finished. A broker
/// that gives a waiting order back to be placed at another broker ends its own record with the
/// reason `Moved`: that is no result of the order, so it says `moved`, not `finished`.
pub fn event_line(event: &QueueEvent, job: &JobId) -> Option<String> {
    match event {
        QueueEvent::JobStarted { job: j, runner } if j == job => {
            Some(format!("running on runner {runner}"))
        }
        QueueEvent::StepChanged { job: j, step }
            if j == job && step.state == StepState::Running =>
        {
            Some(format!("step {}", step.name))
        }
        QueueEvent::JobFinished {
            job: j,
            reason: Some(ReasonCode::Moved),
            ..
        } if j == job => Some("moved: a broker gave the order back, it starts at another broker".into()),
        QueueEvent::JobFinished {
            job: j,
            reason: Some(ReasonCode::Rejected(RejectReason::RunnerOffline)),
            ..
        } if j == job => Some(
            "returned: the runners that suit the order stayed offline for an hour, the hub looks for another broker or refuses it"
                .into(),
        ),
        QueueEvent::JobFinished { job: j, state, .. } if j == job => {
            Some(format!("finished: {}", format!("{state:?}").to_lowercase()))
        }
        _ => None,
    }
}

/// Whether `event` can change why a waiting order waits: another order started or finished, a
/// runner came or went.
pub fn needs_reexplain(event: &QueueEvent) -> bool {
    matches!(
        event,
        QueueEvent::JobStarted { .. }
            | QueueEvent::JobFinished { .. }
            | QueueEvent::RunnerOnline { .. }
            | QueueEvent::RunnerOffline { .. }
            | QueueEvent::RunnerChanged { .. }
    )
}

/// Where the order ran, as far as the event stream of the hub told while `wait` followed it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// The runner it started on (with its broker when the hub names it).
    pub runner: Option<String>,
    /// A broker gave the order back and it started at another one.
    pub moved: bool,
}

impl Place {
    /// Takes in `event` when it concerns `job`.
    pub fn observe(&mut self, event: &QueueEvent, job: &JobId) {
        match event {
            QueueEvent::JobStarted { job: j, runner } if j == job => {
                self.runner = Some(runner.to_string());
            }
            QueueEvent::JobFinished {
                job: j,
                reason: Some(ReasonCode::Moved),
                ..
            } if j == job => self.moved = true,
            _ => {}
        }
    }

    /// The line printed after the result: where the order ran; `None` when that is not known.
    pub fn line(&self, job: &JobId) -> Option<String> {
        let runner = self.runner.as_deref()?;
        let moved = if self.moved {
            ", moved from the broker that took it first"
        } else {
            ""
        };
        Some(format!("job {job}: ran on runner {runner}{moved}"))
    }
}

/// How long `wait` may stay silent before it prints a line to say it is still waiting: an agent
/// environment interrupts a command that prints nothing for about two minutes.
pub const HEARTBEAT_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// The line printed once per silent interval: the time since the wait began and the state.
pub fn heartbeat_line(elapsed_s: u64, state: &str) -> String {
    format!("still running, {elapsed_s} s elapsed, state={state}")
}

/// The state `wait` reports in its heartbeat and the signal that resets its silence timer.
#[derive(Debug)]
pub struct Pulse {
    state: std::sync::Mutex<String>,
    spoke: tokio::sync::Notify,
}

impl Default for Pulse {
    fn default() -> Self {
        Pulse {
            state: std::sync::Mutex::new("waiting".into()),
            spoke: tokio::sync::Notify::new(),
        }
    }
}

impl Pulse {
    /// Records that a line was printed: the silence starts again.
    pub fn spoke(&self) {
        self.spoke.notify_one();
    }

    /// Replaces the state the heartbeat names.
    pub fn set_state(&self, state: &str) {
        if let Ok(mut s) = self.state.lock() {
            *s = state.to_string();
        }
    }

    fn state(&self) -> String {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// Hands `out` a [`heartbeat_line`] after every `every` of silence, until the caller drops this
/// future; [`Pulse::spoke`] restarts the silence.
pub async fn beat(every: std::time::Duration, pulse: &Pulse, mut out: impl FnMut(String)) {
    let began = tokio::time::Instant::now();
    loop {
        tokio::select! {
            () = pulse.spoke.notified() => {}
            () = tokio::time::sleep(every) => {
                out(heartbeat_line(began.elapsed().as_secs(), &pulse.state()));
            }
        }
    }
}

/// Whether `wait` prints the heartbeat: not when both outputs are terminals, where a person sees
/// the lines and the wait; not with `--json`, whose output stays as it is.
pub fn heartbeat_wanted(json: bool, stdout_terminal: bool, stderr_terminal: bool) -> bool {
    !json && !(stdout_terminal && stderr_terminal)
}

/// The heartbeat of `wait` to standard error, or never when [`heartbeat_wanted`] says no.
pub async fn heartbeat(pulse: &Pulse, json: bool) {
    use std::io::IsTerminal;
    let wanted = heartbeat_wanted(
        json,
        std::io::stdout().is_terminal(),
        std::io::stderr().is_terminal(),
    );
    if !wanted {
        return std::future::pending().await;
    }
    beat(HEARTBEAT_EVERY, pulse, |line| {
        let _ = writeln!(std::io::stderr(), "{line}");
    })
    .await
}

/// One JSON object for `text`.
pub fn line_json(job: &JobId, text: &str) -> String {
    serde_json::json!({ "job": job, "event": text }).to_string()
}

fn print(job: &JobId, text: &str, json: bool, pulse: &Pulse) {
    pulse.spoke();
    let line = if json {
        line_json(job, text)
    } else {
        format!("{job}: {text}")
    };
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// Prints the state of `job` and every change of it until the caller drops this future: the
/// reason it waits now (asked again when the queue changes, printed only when it differs), then
/// the lines of [`event_line`]. A hub or an event stream that does not answer ends the printing
/// quietly: `wait` itself goes on.
pub async fn watch(
    layout: &Layout,
    job: JobId,
    json: bool,
    place: std::sync::Arc<std::sync::Mutex<Place>>,
    pulse: std::sync::Arc<Pulse>,
) {
    let Ok(client) = hub(layout).await else {
        return std::future::pending().await;
    };
    if client.send(&CliRequest::Events).await.is_err() {
        return std::future::pending().await;
    }
    let mut last = String::new();
    let ask = |state: &mut String, text: String| {
        if *state != text {
            print(&job, &text, json, &pulse);
            *state = text;
        }
    };
    if let Ok((_, text)) = explain_now(layout, &job).await {
        ask(&mut last, text);
    }
    while let Ok(reply) = client.recv::<CliReply>().await {
        let CliReply::Event(e) = reply else { continue };
        if let Ok(mut p) = place.lock() {
            p.observe(&e.event, &job);
        }
        match &e.event {
            QueueEvent::JobStarted { job: j, .. } if *j == job => pulse.set_state("running"),
            QueueEvent::JobFinished { job: j, .. } if *j == job => pulse.set_state("finished"),
            _ => {}
        }
        if let Some(line) = event_line(&e.event, &job) {
            ask(&mut last, line);
        } else if needs_reexplain(&e.event) && last.starts_with("waits") {
            if let Ok((_, text)) = explain_now(layout, &job).await {
                ask(&mut last, text);
            }
        }
    }
    std::future::pending::<()>().await
}

async fn explain_now(layout: &Layout, job: &JobId) -> Result<(String, String), String> {
    let client = hub(layout).await?;
    let found = explain(&client, job, None).await;
    client.close().await;
    found
}
