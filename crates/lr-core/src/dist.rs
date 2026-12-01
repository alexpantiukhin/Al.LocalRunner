//! A mergeable distribution of non-negative integers with approximate percentiles.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const BUCKETS: usize = 200;
const LAST: u16 = (BUCKETS - 1) as u16;

fn bounds() -> &'static [u64; BUCKETS] {
    static BOUNDS: OnceLock<[u64; BUCKETS]> = OnceLock::new();
    BOUNDS.get_or_init(|| {
        let mut b = [0u64; BUCKETS];
        for i in 1..BUCKETS {
            let prev = b[i - 1];
            let grown = ((u128::from(prev) * 12).div_ceil(10)).min(u128::from(u64::MAX)) as u64;
            b[i] = grown.max(prev.saturating_add(1));
        }
        b
    })
}

fn bucket_of(v: u64) -> u16 {
    let at = bounds().partition_point(|&b| b < v);
    at.min(BUCKETS - 1) as u16
}

/// A distribution that records values into fixed logarithmic buckets and merges with another one.
/// The bucket scheme is frozen on the wire: a change of it needs a new field, not a new meaning
/// of the bucket indexes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dist {
    count: u64,
    sum: u64,
    min: u64,
    max: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    buckets: Vec<(u16, u64)>,
}

/// The figures of a non-empty distribution; percentiles are bucket bounds, at most a fifth above the true value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub count: u64,
    pub min: u64,
    pub avg: u64,
    pub median: u64,
    pub p95: u64,
    pub max: u64,
}

impl Dist {
    /// Adds one value.
    pub fn record(&mut self, v: u64) {
        if self.count == 0 {
            self.min = v;
            self.max = v;
        } else {
            self.min = self.min.min(v);
            self.max = self.max.max(v);
        }
        self.count = self.count.saturating_add(1);
        self.sum = self.sum.saturating_add(v);
        self.add_bucket(bucket_of(v), 1);
    }

    fn add_bucket(&mut self, idx: u16, n: u64) {
        match self.buckets.binary_search_by_key(&idx, |&(i, _)| i) {
            Ok(at) => self.buckets[at].1 = self.buckets[at].1.saturating_add(n),
            Err(at) => self.buckets.insert(at, (idx, n)),
        }
    }

    /// Folds another distribution into this one.
    pub fn merge(&mut self, other: &Dist) {
        if other.count == 0 {
            return;
        }
        if self.count == 0 {
            self.min = other.min;
            self.max = other.max;
        } else {
            self.min = self.min.min(other.min);
            self.max = self.max.max(other.max);
        }
        self.count = self.count.saturating_add(other.count);
        self.sum = self.sum.saturating_add(other.sum);
        for &(idx, n) in &other.buckets {
            self.add_bucket(idx.min(LAST), n);
        }
    }

    /// True when nothing was recorded.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn percentile(&self, pct: u128) -> u64 {
        let rank = (pct * u128::from(self.count)).div_ceil(100).max(1);
        let mut seen: u128 = 0;
        for &(idx, n) in &self.buckets {
            seen += u128::from(n);
            if seen >= rank {
                return bounds()[usize::from(idx).min(BUCKETS - 1)].clamp(self.min, self.max);
            }
        }
        self.max
    }

    /// The figures of the distribution, or none when it is empty.
    pub fn summary(&self) -> Option<Summary> {
        if self.count == 0 {
            return None;
        }
        Some(Summary {
            count: self.count,
            min: self.min,
            avg: self.sum / self.count,
            median: self.percentile(50),
            p95: self.percentile(95),
            max: self.max,
        })
    }
}
