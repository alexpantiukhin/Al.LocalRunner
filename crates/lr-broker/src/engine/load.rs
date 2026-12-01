use super::read::SCAN_LIMIT;
use super::Engine;
use crate::api::Viewer;
use crate::load::{compute_load, window_start};
use lr_abstractions::JobFilter;
use lr_core::{ClientView, Requirements};
use lr_proto::{LoadFilter, ReadReply};
use std::collections::BTreeMap;

impl Engine {
    pub(super) async fn load(
        &self,
        viewer: &Viewer,
        asker: &ClientView,
        f: LoadFilter,
    ) -> ReadReply {
        let now = self.now();
        let query = JobFilter {
            client: if viewer.owner {
                f.client.clone()
            } else {
                Some(viewer.key.clone())
            },
            runner: f.runner.clone(),
            ran_since: Some(window_start(&f, now)),
            limit: Some(SCAN_LIMIT),
            ..JobFilter::default()
        };
        match self.store.jobs(&query).await {
            Ok(jobs) => {
                let capacity: BTreeMap<String, (u64, u32)> = self
                    .runners
                    .iter()
                    .map(|(name, slot)| (name.clone(), (slot.caps.mem_mb, slot.caps.cpu)))
                    .collect();
                let truncated = jobs.len() == SCAN_LIMIT;
                let mut fitting = |req: &Requirements| -> Vec<String> {
                    self.fit_list(asker, req)
                        .into_iter()
                        .filter(|fit| fit.fits)
                        .map(|fit| fit.runner)
                        .collect()
                };
                let view = compute_load(&jobs, &f, now, &capacity, truncated, &mut fitting);
                ReadReply::Load(Box::new(view))
            }
            Err(e) => ReadReply::Failed {
                message: e.to_string(),
            },
        }
    }
}
