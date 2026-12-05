use lr_core::VariantWhen;
use lr_proto::{CardRow, CardTone, JobNeeds};

fn listed<'a>(items: impl IntoIterator<Item = &'a String>) -> String {
    items
        .into_iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

fn any_of(key: &str, values: &[String]) -> Option<String> {
    (!values.is_empty()).then(|| format!("{key} {}", values.join(" or ")))
}

fn filter_text(w: &VariantWhen) -> String {
    let zones: Vec<String> = w.zones.iter().map(|z| z.as_str().to_string()).collect();
    [
        any_of("zones", &zones),
        any_of("platform", &w.os),
        any_of("tags", &w.tags),
        any_of("programs", &w.programs),
        any_of("runners", &w.runners),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

fn push(rows: &mut Vec<CardRow>, label: &str, value: String) {
    if !value.is_empty() {
        rows.push(CardRow::new(label, value, CardTone::Plain));
    }
}

/// What a job needs from a runner as rows, in the order of the profile keys, for the CLI and
/// the dashboard alike. A row with an empty value is left out; the arguments are shown as the
/// submitter gave them and the secrets by name only.
pub fn needs_rows(n: &JobNeeds) -> Vec<CardRow> {
    let r = &n.requirements;
    let mut rows: Vec<CardRow> = Vec::new();
    push(
        &mut rows,
        "platform",
        r.platform.clone().unwrap_or_default(),
    );
    push(&mut rows, "timeout_s", r.timeout_s.to_string());
    push(&mut rows, "mem_mb", r.mem_mb.to_string());
    push(&mut rows, "cpu", r.cpu.to_string());
    if r.disk_mb > 0 {
        push(&mut rows, "disk_mb", r.disk_mb.to_string());
    }
    let programs: Vec<&str> = r.programs.iter().map(|p| p.name.as_str()).collect();
    push(&mut rows, "programs", programs.join(", "));
    push(&mut rows, "tags", listed(&r.tags));
    push(&mut rows, "exclusive", listed(&r.exclusive));
    push(&mut rows, "services", listed(&r.services));
    push(&mut rows, "cache", listed(&r.cache));
    push(&mut rows, "commands", listed(&r.commands));
    if n.zones_default {
        push(&mut rows, "zones", "any (default)".into());
    } else {
        let zones: Vec<&str> = r.zones.iter().flatten().map(|z| z.as_str()).collect();
        push(&mut rows, "zones", zones.join(", "));
    }
    for (i, (zone, filters)) in r.variant_gate.iter().enumerate() {
        let text: Vec<String> = filters.iter().map(filter_text).collect();
        rows.push(CardRow::new(
            if i == 0 { "variants" } else { "" },
            format!("zone {}: {}", zone.as_str(), text.join("; ")),
            CardTone::Plain,
        ));
    }
    let args: Vec<String> = n.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
    push(&mut rows, "args", args.join(", "));
    if !r.secrets.is_empty() {
        push(
            &mut rows,
            "secrets",
            format!("{} (names only)", listed(&r.secrets)),
        );
    }
    rows
}
