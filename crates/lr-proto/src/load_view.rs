use lr_core::{Dist, Timestamp};
use serde::{Deserialize, Serialize};

/// Filter of `load`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadFilter {
    /// Only runs of this client key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// Only runs on this runner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    /// Only runs from this time on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Timestamp>,
}

/// Load of a set of runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunLoad {
    /// Runs counted.
    #[serde(default)]
    pub runs: u64,
    /// Runs that were lost.
    #[serde(default)]
    pub lost: u64,
    /// Time the runs held a runner, ms.
    #[serde(default)]
    pub busy_ms: u64,
    /// Declared memory times run time, MB*ms.
    #[serde(default)]
    pub mem_mb_ms: u64,
    /// Declared cores times run time, core*ms.
    #[serde(default)]
    pub cpu_ms: u64,
    /// Time in the queue, ms.
    #[serde(default)]
    pub wait_ms: Dist,
    /// Run time, ms.
    #[serde(default)]
    pub run_ms: Dist,
    /// Declared memory, MB.
    #[serde(default)]
    pub req_mem_mb: Dist,
    /// Declared cores.
    #[serde(default)]
    pub req_cpu: Dist,
    /// Declared timeout, s.
    #[serde(default)]
    pub req_timeout_s: Dist,
    /// Measured peak memory, MB.
    #[serde(default)]
    pub peak_mem_mb: Dist,
    /// Measured peak as a percentage of the declared memory.
    #[serde(default)]
    pub peak_vs_req_pct: Dist,
}

/// Why a runner takes the load it takes: of the runs of the window whose stored requirements
/// could be read, judged against the runners as they are now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FitCount {
    /// Runs that fit this runner and no other.
    #[serde(default)]
    pub only_here: u64,
    /// Runs that fit this runner and at least one more.
    #[serde(default)]
    pub any: u64,
}

/// Load of one runner with its capacity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerLoad {
    /// Runner name.
    pub runner: String,
    /// Memory of the runner, MB.
    #[serde(default)]
    pub mem_mb: u64,
    /// Cores of the runner.
    #[serde(default)]
    pub cpu: u32,
    /// Runs on it.
    #[serde(default)]
    pub load: RunLoad,
    /// The runs of the window this runner alone fits and those it shares with other runners;
    /// absent from older brokers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fits: Option<FitCount>,
}

/// Load of one client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientLoad {
    /// Client key.
    pub client: String,
    /// Client label.
    #[serde(default)]
    pub label: String,
    /// Runs of the client.
    #[serde(default)]
    pub load: RunLoad,
}

/// Orders the broker refused at intake for one reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedCount {
    /// Reason code, `rejected_*`.
    pub code: String,
    /// Orders refused for it.
    #[serde(default)]
    pub orders: u64,
    /// The explanation stored with the first of them.
    #[serde(default)]
    pub example: String,
    /// Labels (or keys) of the clients whose orders were refused.
    #[serde(default)]
    pub clients: Vec<String>,
}

/// Answer to `load`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadView {
    /// When the answer was computed.
    pub now: Timestamp,
    /// Start of the window the answer covers.
    pub since: Timestamp,
    /// The window was cut because there were more runs than the broker reads.
    #[serde(default)]
    pub truncated: bool,
    /// All runs of the window.
    #[serde(default)]
    pub all: RunLoad,
    /// By runner.
    #[serde(default)]
    pub runners: Vec<RunnerLoad>,
    /// By client.
    #[serde(default)]
    pub clients: Vec<ClientLoad>,
    /// Orders the broker refused in the window, by reason; they count in no other figure.
    /// Absent from older brokers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected: Option<Vec<RejectedCount>>,
}
