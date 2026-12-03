//! How long a waiting order typically waits: from the finished runs of the profiles that stand
//! ahead of it, not from their timeouts. The bound of the broker stays the upper limit.

use lr_core::JobState;
use lr_proto::{JobSummary, WaitDetail};
use std::collections::BTreeMap;

/// Per profile, the median duration in seconds of its passed runs and how many runs it rests on.
pub fn medians(history: &[JobSummary]) -> BTreeMap<String, (u64, usize)> {
    let mut per: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for s in history.iter().filter(|s| s.state == JobState::Passed) {
        let (Some(profile), Some(start), Some(end)) =
            (s.profile.as_ref(), s.started_at, s.finished_at)
        else {
            continue;
        };
        per.entry(profile.clone())
            .or_default()
            .push(end.0.saturating_sub(start.0) / 1000);
    }
    per.into_iter()
        .map(|(profile, mut v)| {
            v.sort_unstable();
            (profile, (v[v.len() / 2], v.len()))
        })
        .collect()
}

/// The typical wait in seconds for the jobs ahead in `detail`, run one after another: what is
/// left of the typical run for a running job, all of it for a queued one. `None` when a job
/// ahead is unnamed or its profile has no finished run to go by.
pub fn typical_wait_s(
    detail: &WaitDetail,
    medians: &BTreeMap<String, (u64, usize)>,
) -> Option<u64> {
    if detail.unnamed > 0 {
        return None;
    }
    let mut total = 0u64;
    for b in &detail.blocking {
        let (typical, _) = medians.get(b.profile.as_deref()?)?;
        total += if b.running {
            typical.saturating_sub(b.elapsed_s)
        } else {
            *typical
        };
    }
    Some(total)
}

/// How a typical wait reads in `status`.
pub fn typical_text(seconds: u64) -> String {
    match seconds {
        0 => "typically any moment now".to_string(),
        1..=59 => format!("typically about {seconds} s"),
        60..=3599 => format!("typically about {} min", seconds.div_ceil(60)),
        _ => format!(
            "typically about {} h {} min",
            seconds / 3600,
            seconds / 60 % 60
        ),
    }
}
