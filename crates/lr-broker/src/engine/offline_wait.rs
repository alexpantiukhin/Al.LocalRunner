use super::Engine;
use lr_abstractions::JobKey;
use lr_core::{check_runners, Reject, Timestamp, Wait};
use lr_proto::{ReasonCode, RejectReason};
use std::collections::HashSet;

/// How long an order may wait for runners that are all offline before the broker gives it back.
pub(crate) const OFFLINE_WAIT_S: u64 = 3600;

const OFFLINE_HINT: &str =
    "every runner that may take the order stayed offline, or did not report its secrets, for an hour";

impl Engine {
    /// Remembers since when each queued order waits only for offline runners; an order that waits
    /// for something else, or no longer waits, is forgotten.
    pub(crate) fn note_offline(&mut self, waiting: &[(lr_core::JobId, Wait)], now: Timestamp) {
        let offline: HashSet<JobKey> = waiting
            .iter()
            .filter(|(_, wait)| matches!(wait, Wait::RunnerOffline { .. }))
            .filter_map(|(id, _)| {
                self.queue
                    .iter()
                    .find(|j| &j.internal == id)
                    .map(|j| j.key.clone())
            })
            .collect();
        self.offline_since.retain(|key, _| offline.contains(key));
        for key in offline {
            self.offline_since.entry(key).or_insert(now);
        }
    }

    /// Gives back the orders that waited [`OFFLINE_WAIT_S`] for offline runners: the hub looks for
    /// another broker and refuses the order when there is none. An order whose hub is away stays
    /// queued, for the orphan policy to decide, and goes back once the hub returns. True when an
    /// order went back.
    pub(crate) async fn expire_offline(&mut self, now: Timestamp) -> bool {
        let due: Vec<JobKey> = self
            .offline_since
            .iter()
            .filter(|(key, since)| {
                now >= since.plus_secs(OFFLINE_WAIT_S) && self.hubs.contains_key(&key.client)
            })
            .map(|(key, _)| key.clone())
            .collect();
        let mut gave = false;
        for key in due {
            self.offline_since.remove(&key);
            let Some(i) = self.queue.iter().position(|j| j.key == key) else {
                continue;
            };
            let job = self.queue.remove(i);
            let code = ReasonCode::Rejected(RejectReason::RunnerOffline);
            match self.give_back(job, code, OFFLINE_HINT).await {
                Some(job) => self.queue.insert(i, job),
                None => gave = true,
            }
        }
        gave
    }

    /// Refuses the queued orders that no known runner can supply any more because of a secret,
    /// after a runner reported its declarations: with every requested secret the order fits
    /// no runner, without its secrets it would. The refusal carries the reasons of each runner,
    /// as at intake. Orders that a runner may still take, or that do not fit for another
    /// reason, stay.
    pub(crate) async fn recheck_secrets(&mut self) {
        let views = self.runner_views();
        let due: Vec<(JobKey, String)> = self
            .queue
            .iter()
            .filter(|j| !j.entry.order.requirements.secrets.is_empty())
            .filter_map(|j| {
                let Err(r @ Reject::NoMatchingRunner { .. }) =
                    check_runners(&j.entry, &views, &self.site)
                else {
                    return None;
                };
                let mut bare = j.entry.clone();
                bare.order.requirements.secrets.clear();
                check_runners(&bare, &views, &self.site)
                    .is_ok()
                    .then(|| (j.key.clone(), r.to_string()))
            })
            .collect();
        for (key, detail) in due {
            self.offline_since.remove(&key);
            let Some(i) = self.queue.iter().position(|j| j.key == key) else {
                continue;
            };
            let job = self.queue.remove(i);
            let code = ReasonCode::Rejected(RejectReason::NoMatchingRunner);
            if let Some(job) = self.give_back(job, code, &detail).await {
                self.queue.insert(i, job);
            }
        }
    }
}
