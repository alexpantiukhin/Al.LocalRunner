use super::retry::Retry;
use super::start::StartWrite;
use super::{Cancel, Engine, Job};
use crate::policy::{OrphanQueued, OrphanRunning};
use lr_abstractions::{Applied, Transition};
use lr_core::{JobState, Timestamp};
use lr_proto::ReasonCode;
use std::collections::BTreeSet;

const BROKER: &str = "broker";

pub(crate) fn held_deadline(job: &Job, grace_s: u64) -> Option<Timestamp> {
    if job.started_at.is_some() {
        return None;
    }
    Some(job.gone_since?.plus_secs(grace_s))
}

/// When an order assigned to a runner that has not reported the start goes back to the queue:
/// `None` for a started order, one the runner has dropped off (its own hold applies) and one
/// that is being cancelled.
pub(crate) fn start_deadline(job: &Job, start_s: u64) -> Option<Timestamp> {
    if job.started_at.is_some() || job.gone_since.is_some() || job.cancel.is_some() {
        return None;
    }
    job.runner.as_ref()?;
    Some(job.assigned_at.plus_secs(start_s))
}

pub(crate) fn lost_deadline(job: &Job, grace_s: u64) -> Option<Timestamp> {
    let started = job.started_at?;
    let timeout_s = job.entry.order.requirements.timeout_s;
    let due = started.plus_secs(timeout_s).plus_secs(grace_s);
    Some(
        job.lost_floor
            .map_or(due, |f| due.max(f.plus_secs(grace_s))),
    )
}

fn absence_cancel() -> Cancel {
    Cancel {
        by: BROKER.into(),
        reason: ReasonCode::HubAbsent.to_string(),
        code: ReasonCode::HubAbsent,
        detail: None,
        sent: false,
    }
}

impl Engine {
    pub(crate) async fn expire(&mut self) {
        let now = self.now();
        let grace_s = self.lost_kill_s();
        let due: Vec<usize> = (0..self.active.len())
            .filter(|&i| lost_deadline(&self.active[i], grace_s).is_some_and(|d| now >= d))
            .collect();
        let mut changed = !due.is_empty();
        for i in due.into_iter().rev() {
            let job = self.active.remove(i);
            self.lose(job, now, ReasonCode::RunnerLost).await;
        }
        let held: Vec<usize> = (0..self.active.len())
            .filter(|&i| held_deadline(&self.active[i], grace_s).is_some_and(|d| now >= d))
            .collect();
        changed |= !held.is_empty();
        for i in held.into_iter().rev() {
            let job = self.active.remove(i);
            self.requeue_or_retry(job).await;
        }
        let start_s = self.start_s();
        let unstarted: Vec<usize> = (0..self.active.len())
            .filter(|&i| start_deadline(&self.active[i], start_s).is_some_and(|d| now >= d))
            .collect();
        changed |= !unstarted.is_empty();
        for i in unstarted.into_iter().rev() {
            let job = self.active.remove(i);
            self.diag(
                lr_abstractions::Level::Warn,
                "order not started by its runner in time, back to the queue",
                &[
                    ("job", &job.key.job.0),
                    ("runner", job.runner.as_deref().unwrap_or_default()),
                    ("start_s", &start_s.to_string()),
                ],
            );
            self.requeue_or_retry(job).await;
        }
        let past_grace = now >= self.booted_at.plus_secs(grace_s);
        if past_grace {
            for slot in self.runners.values_mut() {
                slot.restored = false;
            }
        }
        let mut hold_ended = false;
        for slot in self.runners.values_mut() {
            if slot.hold_until.is_some_and(|until| now >= until) {
                slot.hold_until = None;
                hold_ended = true;
            }
        }
        if hold_ended {
            self.return_stranded().await;
            changed = true;
        }
        if self.restored && past_grace {
            self.restored = false;
            self.return_stranded().await;
            changed = true;
        }
        changed |= self.expire_offline(now).await;
        changed |= self.run_retries().await;
        changed |= self.orphans(now).await;
        if changed {
            self.plan().await;
        }
    }

    pub(crate) async fn lose(&mut self, mut job: Job, now: Timestamp, code: ReasonCode) {
        if job.start_unsaved {
            if let StartWrite::Pending(e) = self.save_start(&mut job, false).await {
                return self.retry_later("mark a run lost", &e, Retry::Lose(job, code));
            }
        }
        let mut t = Transition::to(JobState::Lost, now);
        t.cancel_reason = Some(code.to_string());
        match self.store.transition(&job.key, t).await {
            Ok(Applied::Changed) => {}
            Ok(Applied::Ignored) => return,
            Err(e) => return self.retry_later("mark a run lost", &e, Retry::Lose(job, code)),
        }
        let detail = job.runner.as_ref().map(|r| match code {
            ReasonCode::RunnerRemoved => format!("runner {r} removed"),
            _ => format!("runner {r} did not report in time"),
        });
        self.finish(&job, JobState::Lost, None, Some(code), detail)
            .await;
    }

    async fn orphans(&mut self, now: Timestamp) -> bool {
        let orphans = self.policy.file().orphans.clone();
        let absent_ms = orphans.absent_after_min.get().saturating_mul(60_000);
        let clients: BTreeSet<String> = self
            .queue
            .iter()
            .chain(self.active.iter())
            .map(|j| j.key.client.clone())
            .filter(|k| !self.hubs.contains_key(k))
            .filter(|k| {
                let since = self.client_seen.get(k).copied().unwrap_or(self.booted_at);
                now.0 >= since.0.saturating_add(absent_ms)
            })
            .collect();
        if clients.is_empty() {
            return false;
        }
        let mut changed = false;
        if orphans.queued == OrphanQueued::Cancel {
            let (gone, keep): (Vec<Job>, Vec<Job>) = std::mem::take(&mut self.queue)
                .into_iter()
                .partition(|j| clients.contains(&j.key.client));
            self.queue = keep;
            changed |= !gone.is_empty();
            for job in gone {
                self.cancel_waiting(job, absence_cancel()).await;
            }
        }
        if orphans.running == OrphanRunning::Cancel {
            let targets: Vec<usize> = (0..self.active.len())
                .filter(|&i| {
                    let j = &self.active[i];
                    clients.contains(&j.key.client) && j.cancel.is_none()
                })
                .collect();
            for i in targets {
                self.mark_cancel(i, absence_cancel()).await;
            }
        }
        changed
    }
}
