use super::admission::ForeignLoad;
use super::error::PolicyWarning;
use super::file::{HostResources, PolicyFile};
use super::resources::{ResourceMode, DEFAULT_HEADROOM};
use super::rules::{display_name, has_action, RuleEntry};
use super::sections::{AllowEntry, CacheShare, CommandMode, OthersOrders, TimeoutAboveMax};
use ipnet::IpNet;
use lr_core::{Condition, NumAttr, NumTest, Rule, Term, DEFAULT_MEM_HEADROOM_MB};

/// IPv4 ranges shorter than this prefix are reported as too wide.
pub const WIDE_V4_PREFIX: u8 = 16;

/// IPv6 ranges shorter than this prefix are reported as too wide.
pub const WIDE_V6_PREFIX: u8 = 48;

/// Warnings of `policy check` and `policy reload` (spec 3.5, 11.1): they do not stop the file
/// from applying. `host` fills the parts of `[pool]` the owner leaves out.
pub fn check(file: &PolicyFile, host: &HostResources) -> Vec<PolicyWarning> {
    let mut out = Vec::new();
    rule_warnings(file, host, &mut out);
    admission_warnings(file, host, &mut out);
    resources_warnings(file, &mut out);
    network_warnings(file, &mut out);
    allow_warnings("secrets.allow", &file.secrets.allow, &mut out);
    allow_warnings("services.allow", &file.services.allow, &mut out);
    secret_warnings(file, &mut out);
    if file.queue.age_after_min.is_some() {
        out.push(PolicyWarning::at(
            "queue",
            Some("age_after_min"),
            None,
            "[queue] age_after_min is no longer used".into(),
        ));
    }
    if file.cache.share == CacheShare::Project {
        out.push(PolicyWarning::at(
            "cache",
            Some("share"),
            None,
            "share = \"project\": one client can plant an artifact into the build of another"
                .into(),
        ));
        let named = file.commands.default == CommandMode::Named
            || file
                .commands
                .client
                .iter()
                .any(|c| c.mode == CommandMode::Named);
        if named {
            out.push(PolicyWarning::at(
                "cache",
                Some("share"),
                None,
                "share = \"project\" with a client limited to [commands] mode = \"named\": the \
                 project is declared by the client, so a limited client can plant an artifact \
                 into the shared cache of trusted builds"
                    .into(),
            ));
        }
    }
    if file.limits.timeout_above_max == TimeoutAboveMax::Trim
        && file.limits.max_job_timeout_s.is_none()
    {
        out.push(PolicyWarning::at(
            "limits",
            Some("timeout_above_max"),
            None,
            "timeout_above_max = \"trim\" without max_job_timeout_s: there is no maximum to trim to"
                .into(),
        ));
    }
    if file.visibility.others_orders == OthersOrders::Full {
        out.push(PolicyWarning::at(
            "visibility",
            Some("others_orders"),
            None,
            "others_orders = \"full\": every client sees projects, directories and \
             commands of the others"
                .into(),
        ));
    }
    out
}

type Field = (&'static str, fn(&Rule) -> bool);

const FIELDS: [Field; 4] = [
    ("priority", |r| r.priority.is_some()),
    ("reserve", |r| r.reserve.is_some()),
    ("quota", |r| r.quota.is_some()),
    ("weight", |r| r.weight.is_some()),
];

fn shadowed_by(rules: &[RuleEntry], index: usize) -> Option<Vec<String>> {
    let rule = &rules[index].rule;
    let mut by = Vec::new();
    for (_, sets) in FIELDS.iter().filter(|(_, sets)| sets(rule)) {
        let earlier = rules[..index]
            .iter()
            .enumerate()
            .find(|(_, e)| sets(&e.rule) && e.rule.when.covers(&rule.when))?;
        let name = display_name(&earlier.1.rule, earlier.0);
        if !by.contains(&name) {
            by.push(name);
        }
    }
    Some(by)
}

fn oversized(when: &Condition, pool_mem_mb: u64) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(m) = when.min_mem_mb.filter(|m| *m > pool_mem_mb) {
        out.push(format!("min_mem_mb = {m}"));
    }
    for term in &when.terms {
        match term {
            Term::Num(NumAttr::MemMb, NumTest::Eq(n)) if *n > pool_mem_mb => {
                out.push(format!("mem_mb = {n}"));
            }
            Term::Num(NumAttr::MemMb, NumTest::Ge(n)) if *n > pool_mem_mb => {
                out.push(format!("mem_mb >= {n}"));
            }
            Term::Num(NumAttr::MemMb, NumTest::Gt(n)) if *n >= pool_mem_mb => {
                out.push(format!("mem_mb > {n}"));
            }
            _ => {}
        }
    }
    out
}

fn rule_warnings(file: &PolicyFile, host: &HostResources, out: &mut Vec<PolicyWarning>) {
    let pool = file.pool.limits(host);
    let mut reserved_cpu = 0u64;
    let mut reserved_mem = 0u64;
    for (i, entry) in file.rules.iter().enumerate() {
        let rule = &entry.rule;
        let name = display_name(rule, i);
        let warn =
            |key: &str, message: String| PolicyWarning::at("rule", Some(key), entry.line, message);
        if !has_action(rule) {
            out.push(warn(
                "when",
                format!("rule {name} sets no priority, reserve, quota or weight"),
            ));
        } else if let Some(by) = shadowed_by(&file.rules, i) {
            out.push(warn(
                "when",
                format!(
                    "rule {name} is never applied: earlier rule {} decides every field it sets",
                    by.join(", ")
                ),
            ));
        }
        for text in oversized(&rule.when, pool.mem_mb) {
            out.push(warn(
                "when",
                format!(
                    "rule {name}: {text} is more than the pool's {} MB; no order that large \
                     is ever accepted",
                    pool.mem_mb
                ),
            ));
        }
        if rule.quota.is_some_and(|q| q.max_running == Some(0)) {
            out.push(warn(
                "quota",
                format!("rule {name}: max_running = 0 refuses every matching order"),
            ));
        }
        if let Some(r) = rule.reserve {
            reserved_cpu += u64::from(r.cpu);
            reserved_mem += r.mem_mb;
        }
    }
    let cpu_full = reserved_cpu > 0 && reserved_cpu >= u64::from(pool.cpu);
    let mem_full = reserved_mem > 0 && reserved_mem >= pool.mem_mb;
    if cpu_full || mem_full {
        out.push(PolicyWarning::at(
            "rule",
            Some("reserve"),
            None,
            format!(
                "reserves take {reserved_cpu} of {} CPU and {reserved_mem} of {} MB: orders \
                 outside them never start",
                pool.cpu, pool.mem_mb
            ),
        ));
    }
}

fn too_wide(net: &IpNet) -> bool {
    match net {
        IpNet::V4(n) => n.prefix_len() < WIDE_V4_PREFIX,
        IpNet::V6(n) => n.prefix_len() < WIDE_V6_PREFIX,
    }
}

fn network_warnings(file: &PolicyFile, out: &mut Vec<PolicyWarning>) {
    for (name, ranges) in &file.networks {
        for net in ranges.iter().filter(|n| too_wide(n)) {
            out.push(PolicyWarning::at(
                "networks",
                Some(name),
                None,
                format!(
                    "{net} is a very wide range: every address in it counts as lan for zone \
                     limits and routing"
                ),
            ));
        }
    }
}

fn allow_warnings(table: &str, entries: &[AllowEntry], out: &mut Vec<PolicyWarning>) {
    for (i, entry) in entries.iter().enumerate() {
        if entry.label.is_empty() {
            out.push(PolicyWarning::at(
                table,
                Some("label"),
                None,
                format!(
                    "entry {} has an empty label: it matches only clients without a label, not any client; \
                     give the label of the client (for example `dev`)",
                    i + 1
                ),
            ));
        }
        if entries[..i].iter().any(|e| e.label == entry.label) {
            out.push(PolicyWarning::at(
                table,
                Some("label"),
                None,
                format!(
                    "entry {} for label `{}` is never used: an earlier entry of that label decides",
                    i + 1,
                    entry.label
                ),
            ));
        }
    }
}

fn secret_warnings(file: &PolicyFile, out: &mut Vec<PolicyWarning>) {
    if file.accepts("same-os-user") {
        return;
    }
    for entry in &file.secrets.allow {
        if entry.names.is_empty() {
            continue;
        }
        let named_entry = file
            .commands
            .client
            .iter()
            .find(|c| c.key.is_none() && c.label.as_deref() == Some(entry.label.as_str()))
            .map(|c| c.mode);
        if named_entry.unwrap_or(file.commands.default) == CommandMode::Named {
            continue;
        }
        out.push(PolicyWarning::at(
            "secrets.allow",
            Some("label"),
            None,
            format!(
                "label `{}` gets secrets but may run any command: the admission holds only with \
                 [commands] mode = \"named\" or a runner under a separate OS user",
                entry.label
            ),
        ));
    }
}

fn admission_warnings(file: &PolicyFile, host: &HostResources, out: &mut Vec<PolicyWarning>) {
    let adm = &file.admission;
    if adm.foreign_load == ForeignLoad::Off {
        if adm.mem_headroom_mb != DEFAULT_MEM_HEADROOM_MB {
            out.push(PolicyWarning::at(
                "admission",
                Some("mem_headroom_mb"),
                None,
                "mem_headroom_mb has no effect while foreign_load = \"off\"".into(),
            ));
        }
        return;
    }
    let pool = file.pool.limits(host).mem_mb;
    if adm.mem_headroom_mb >= pool {
        out.push(PolicyWarning::at(
            "admission",
            Some("mem_headroom_mb"),
            None,
            format!(
                "mem_headroom_mb = {} is not less than the pool's {pool} MB; with a runner that \
                 reports its load no order would ever start",
                adm.mem_headroom_mb
            ),
        ));
    }
}

fn resources_warnings(file: &PolicyFile, out: &mut Vec<PolicyWarning>) {
    let Some(res) = &file.resources else {
        return;
    };
    if res.mode != ResourceMode::Off {
        return;
    }
    for (key, value) in [
        ("mem_headroom", res.mem_headroom),
        ("disk_headroom", res.disk_headroom),
    ] {
        if (value.factor() - DEFAULT_HEADROOM).abs() > f64::EPSILON {
            out.push(PolicyWarning::at(
                "resources",
                Some(key),
                None,
                format!("{key} has no effect while mode = \"off\": peaks are only recorded"),
            ));
        }
    }
}
