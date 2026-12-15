use crate::error::ProfileError;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DEFAULT_JOIN: &str = " ";

/// One `[profile.X.args.<name>]` declaration: a value the submitter fills into the commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgSpec {
    /// Argument name, the `{name}` of the command templates.
    pub name: String,
    /// Allowed values; a typo guard, not a security check.
    pub one_of: Option<Vec<String>>,
    /// Regular expression a whole value must match.
    pub pattern: Option<String>,
    /// Value used when the submitter gives none.
    pub default: Option<String>,
    /// Whether the argument may be given several times.
    pub many: bool,
    /// Separator between the values of a `many` argument.
    pub join: String,
}

impl ArgSpec {
    /// Whether the submitter must give the value: the declaration has no default.
    pub fn required(&self) -> bool {
        self.default.is_none()
    }

    /// The declaration as one phrase for a message: the name, `required` or the default, and
    /// what it accepts.
    pub fn brief(&self) -> String {
        self.brief_used(crate::profile_bind::ArgUse::Always)
    }

    /// [`brief`](ArgSpec::brief) for an argument the commands use as `used`: one without a
    /// default is `required` only when a command always needs it, else `optional` (it stands
    /// only in optional segments) or `unused`.
    pub fn brief_used(&self, used: crate::profile_bind::ArgUse) -> String {
        use crate::profile_bind::ArgUse;
        let mut parts = vec![match (&self.default, used) {
            (Some(d), _) => format!("default {d}"),
            (None, ArgUse::Always) => "required".to_string(),
            (None, ArgUse::OptionalOnly) => "optional".to_string(),
            (None, ArgUse::Never) => "unused".to_string(),
        }];
        if let Some(list) = &self.one_of {
            parts.push(format!("one of {}", list.join("|")));
        }
        if let Some(p) = &self.pattern {
            parts.push(format!("pattern {p}"));
        }
        if self.many {
            parts.push("many".into());
        }
        format!("{} ({})", self.name, parts.join(", "))
    }
}

/// The arguments a profile takes as one list for an error: each with `brief`, `none` when it
/// declares nothing.
pub fn declared_list(specs: &[ArgSpec]) -> String {
    match specs.is_empty() {
        true => "none".to_string(),
        false => specs
            .iter()
            .map(ArgSpec::brief)
            .collect::<Vec<_>>()
            .join("; "),
    }
}

/// [`declared_list`] that labels each argument by how `commands` use it (see
/// [`ArgSpec::brief_used`]).
pub fn declared_list_used(specs: &[ArgSpec], commands: &[&str]) -> String {
    match specs.is_empty() {
        true => "none".to_string(),
        false => specs
            .iter()
            .map(|s| s.brief_used(crate::profile_bind::arg_use(commands, specs, &s.name)))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawArg {
    one_of: Option<Vec<String>>,
    pattern: Option<String>,
    default: Option<String>,
    #[serde(default)]
    many: bool,
    join: Option<String>,
}

pub(crate) fn full_match(pattern: &str) -> Result<Regex, regex::Error> {
    Regex::new(&format!("^(?:{pattern})$"))
}

pub(crate) fn build_args(
    profile: &str,
    raw: BTreeMap<String, RawArg>,
) -> Result<Vec<ArgSpec>, ProfileError> {
    raw.into_iter()
        .map(|(name, a)| build_arg(profile, name, a))
        .collect()
}

fn build_arg(profile: &str, name: String, a: RawArg) -> Result<ArgSpec, ProfileError> {
    let at = format!("args.{name}");
    let bad = |key: &str, reason: &str| {
        let field = if key.is_empty() {
            at.clone()
        } else {
            format!("{at}.{key}")
        };
        Err(ProfileError::invalid(profile, &field, reason))
    };
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return bad("", "the name must be letters, digits and `_`");
    }
    if a.one_of.is_some() && a.pattern.is_some() {
        return bad("", "`one_of` and `pattern` are mutually exclusive");
    }
    if a.join.is_some() && !a.many {
        return bad("join", "`join` needs `many = true`");
    }
    let matcher = match &a.pattern {
        Some(p) => match full_match(p) {
            Ok(r) => Some(r),
            Err(e) => return bad("pattern", &e.to_string()),
        },
        None => None,
    };
    if let Some(d) = &a.default {
        if a.one_of.as_ref().is_some_and(|list| !list.contains(d)) {
            return bad("default", "the default is not in `one_of`");
        }
        if matcher.as_ref().is_some_and(|r| !r.is_match(d)) {
            return bad("default", "the default does not match `pattern`");
        }
    }
    Ok(ArgSpec {
        name,
        one_of: a.one_of,
        pattern: a.pattern,
        default: a.default,
        many: a.many,
        join: a.join.unwrap_or_else(|| DEFAULT_JOIN.to_string()),
    })
}
