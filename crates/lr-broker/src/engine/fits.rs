use super::{Client, Engine};
use lr_core::{routing::suitable_for, ClientView, Requirements};
use lr_proto::{RunnerFit, RunnerLiveness, LONG_OFFLINE_S};

pub(crate) fn client_view(client: &Client) -> ClientView {
    ClientView {
        key: client.key.clone(),
        label: client.label.clone(),
        machine_id: client.machine_id.clone(),
        endpoint: client.endpoint.clone(),
    }
}

impl Engine {
    fn verdicts(&self, client: &ClientView, req: &Requirements) -> Vec<(RunnerFit, bool)> {
        let now = self.now();
        self.runner_views()
            .iter()
            .filter_map(|view| {
                let slot = self.runners.get(&view.name)?;
                let state = slot.liveness(now);
                let long_offline = state == RunnerLiveness::Offline
                    && now.millis_since(slot.last_heard) / 1000 >= LONG_OFFLINE_S;
                let reasons = match suitable_for(client, req, view, &self.site) {
                    Ok(_) => Vec::new(),
                    Err(m) => m.reasons.iter().map(ToString::to_string).collect(),
                };
                let fit = RunnerFit {
                    runner: view.name.clone(),
                    fits: reasons.is_empty(),
                    reasons,
                    state,
                };
                Some((fit, long_offline))
            })
            .collect()
    }

    /// The verdict of every runner for the requirements `req` of an order of `client`, by the
    /// scheduler's own check, with the state of each runner; runners offline for
    /// `LONG_OFFLINE_S` or longer are left out. The zone of a runner is judged relative to
    /// `client`: the client of the order while it is queued or running, the client that asks for
    /// a finished job or a bare requirements query (as `RunnerInfo.zone` is).
    pub(crate) fn fit_list(&self, client: &ClientView, req: &Requirements) -> Vec<RunnerFit> {
        self.verdicts(client, req)
            .into_iter()
            .filter(|(_, long_offline)| !long_offline)
            .map(|(fit, _)| fit)
            .collect()
    }

    /// The runners that do not suit `req`, long offline ones included, as `name: reasons`,
    /// sorted.
    pub(crate) fn refused(&self, client: &ClientView, req: &Requirements) -> Vec<String> {
        let mut refused: Vec<String> = self
            .verdicts(client, req)
            .into_iter()
            .filter(|(fit, _)| !fit.fits)
            .map(|(fit, _)| format!("{}: {}", fit.runner, fit.reasons.join("; ")))
            .collect();
        refused.sort();
        refused
    }
}
