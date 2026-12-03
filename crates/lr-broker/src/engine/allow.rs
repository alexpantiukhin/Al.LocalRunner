use super::Engine;
use crate::policy::CommandMode;
use lr_core::QueueEntry;
use lr_proto::{OrderSpec, RejectReason};
use std::collections::BTreeSet;

fn shell_word(value: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._:/@-".contains(c);
    if !value.is_empty() && value.chars().all(plain) {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "''"))
    }
}

fn named_rule(label: &str) -> String {
    format!("label {label} may use only the names from the runner list")
}

const RESTARTED: &str = "runners have not come back after the broker restart, retry";

impl Engine {
    pub(crate) fn allowed(
        &self,
        entry: &QueueEntry,
        spec: &OrderSpec,
    ) -> Result<(), (RejectReason, String)> {
        self.allowed_secrets_and_services(entry)?;
        let label = &entry.client.label;
        if self.policy.file().command_mode(&entry.client.key, label) == CommandMode::Named {
            self.named_only(label, spec)?;
        }
        Ok(())
    }

    /// The part of [`Engine::allowed`] that the requirements alone decide, for a verdict on an
    /// order whose steps are not at hand: secrets, services and, under `mode = "named"`, the
    /// command names the requirements carry.
    pub(crate) fn allowed_by_requirements(
        &self,
        entry: &QueueEntry,
    ) -> Result<(), (RejectReason, String)> {
        self.allowed_secrets_and_services(entry)?;
        let label = &entry.client.label;
        let commands = &entry.order.requirements.commands;
        if self.policy.file().command_mode(&entry.client.key, label) == CommandMode::Named {
            self.unknown_command(label, commands.iter().map(String::as_str))?;
        }
        Ok(())
    }

    fn allowed_secrets_and_services(
        &self,
        entry: &QueueEntry,
    ) -> Result<(), (RejectReason, String)> {
        let file = self.policy.file();
        let label = &entry.client.label;
        let req = &entry.order.requirements;
        let secrets = file.secrets_allowed(label);
        if let Some(name) = req.secrets.iter().find(|n| !secrets.contains(n)) {
            return Err((
                RejectReason::SecretNotAllowed,
                self.not_allowed("secret", name, label, &self.secret_hint(label)),
            ));
        }
        if let Some(name) = req
            .services
            .iter()
            .find(|n| !file.service_allowed(label, n))
        {
            return Err((
                RejectReason::ServiceNotAllowed,
                self.not_allowed("service", name, label, ""),
            ));
        }
        Ok(())
    }

    fn secret_hint(&self, label: &str) -> String {
        let entries = &self.policy.file().secrets.allow;
        if entries.is_empty() || entries.iter().any(|e| e.label == label) {
            return String::new();
        }
        let mut labels: Vec<&str> = Vec::new();
        for e in entries {
            let shown = if e.label.is_empty() {
                "(empty)"
            } else {
                e.label.as_str()
            };
            if !labels.contains(&shown) {
                labels.push(shown);
            }
        }
        let mut hint = format!(
            " (no [[secrets.allow]] entry has this label; labels with entries: {}",
            labels.join(", ")
        );
        if !label.is_empty() && entries.iter().any(|e| e.label.is_empty()) {
            hint.push_str("; an entry with an empty label matches only clients without a label");
        }
        hint.push(')');
        hint
    }

    fn not_allowed(&self, what: &str, name: &str, label: &str, hint: &str) -> String {
        let shown = if label.is_empty() { "(empty)" } else { label };
        let file = if self.policy_path.is_empty() {
            String::new()
        } else {
            format!(" in {}", self.policy_path)
        };
        let admin = if self.service_policy {
            ", run it as administrator"
        } else {
            ""
        };
        format!(
            "{what} {name} is not allowed for label {shown}{hint}{file}; to allow it{admin}: localrunner policy allow-{what} {} --label {}",
            shell_word(name),
            shell_word(label)
        )
    }

    pub(crate) fn command_names(
        &self,
        key: &str,
        label: &str,
        spec: &OrderSpec,
    ) -> BTreeSet<String> {
        let commands = spec.all_steps().map(|s| s.command.clone()).collect();
        self.named_commands(key, label, commands)
    }

    pub(crate) fn named_commands(
        &self,
        key: &str,
        label: &str,
        commands: BTreeSet<String>,
    ) -> BTreeSet<String> {
        if self.policy.file().command_mode(key, label) == CommandMode::Named {
            commands
        } else {
            BTreeSet::new()
        }
    }

    fn named_only(&self, label: &str, spec: &OrderSpec) -> Result<(), (RejectReason, String)> {
        let rule = named_rule(label);
        if spec.steps.is_empty() {
            return Err((
                RejectReason::CommandNotAllowed,
                format!("an order without steps names no commands: {rule}"),
            ));
        }
        if !spec.zone_steps.is_empty() || !spec.variants.is_empty() {
            return Err((
                RejectReason::CommandNotAllowed,
                format!("steps per zone are not available to a client limited to names: {rule}"),
            ));
        }
        self.unknown_command(label, spec.all_steps().map(|s| s.command.as_str()))
    }

    fn unknown_command<'a>(
        &self,
        label: &str,
        mut commands: impl Iterator<Item = &'a str>,
    ) -> Result<(), (RejectReason, String)> {
        let rule = named_rule(label);
        let known: BTreeSet<&str> = self
            .runners
            .values()
            .flat_map(|slot| slot.wire.commands.iter().map(String::as_str))
            .collect();
        let Some(command) = commands.find(|c| !known.contains(c)) else {
            return Ok(());
        };
        let restored = self.runners.values().any(|slot| slot.restored);
        let names = match (known.is_empty(), restored) {
            (true, true) => RESTARTED.to_string(),
            (true, false) => "the runners of this broker report no names".to_string(),
            (false, _) => {
                let list: Vec<&str> = known.into_iter().collect();
                let names = format!("runner names: {}", list.join(", "));
                if restored {
                    format!("{names}; {RESTARTED}")
                } else {
                    names
                }
            }
        };
        Err((
            RejectReason::CommandNotAllowed,
            format!(
                "command {command} is not among the runner names: {rule} ({names})"
            ),
        ))
    }
}
