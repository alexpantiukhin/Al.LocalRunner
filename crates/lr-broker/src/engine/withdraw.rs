use super::{Client, ConnId, Engine};
use lr_abstractions::JobKey;
use lr_proto::{BrokerToHub, NotWaiting, ReasonCode, Withdraw};

const MOVED_HINT: &str = "the hub places the order at another broker where it starts now";

impl Engine {
    /// The hub asks for a not yet started order back. The engine handles one message at a
    /// time, so the order is either still queued, and goes back, or already assigned, and
    /// stays: the answer to a late withdraw is the `Started` that follows anyway. An order that is
    /// not queued and has an end (or no record at all) is answered with `NotWaiting`, so the hub
    /// stops asking for it.
    pub(crate) async fn withdraw(&mut self, conn: ConnId, client: &Client, w: Withdraw) {
        let key = JobKey {
            client: client.key.clone(),
            job: w.job,
        };
        let Some(i) = self.queue.iter().position(|j| j.key == key) else {
            return self.not_waiting(conn, key).await;
        };
        let job = self.queue.remove(i);
        if let Some(job) = self.give_back(job, ReasonCode::Moved, MOVED_HINT).await {
            self.queue.insert(i, job);
            return;
        }
        self.plan().await;
    }

    async fn not_waiting(&mut self, conn: ConnId, key: JobKey) {
        let state = match self.store.job(&key).await {
            Ok(Some(rec)) => Some(rec.job.state),
            Ok(None) => None,
            Err(_) => return,
        };
        if state.is_some_and(|s| !s.is_final()) {
            return;
        }
        let msg = BrokerToHub::NotWaiting(NotWaiting {
            job: key.job,
            state,
        });
        self.send(conn, &msg);
    }
}
