use serde::{Deserialize, Serialize};

/// How a row of a card is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardTone {
    /// Ordinary text.
    #[default]
    Plain,
    /// Good: online, available.
    Ok,
    /// Needs a look.
    Warn,
    /// Wrong.
    Bad,
    /// Secondary text.
    Dim,
}

/// One line of a card: a label and a value, the same in the CLI and in the dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRow {
    /// The label, the key of `runner.toml` where the value comes from one.
    pub label: String,
    /// The value.
    pub value: String,
    /// How the value is drawn.
    #[serde(default)]
    pub tone: CardTone,
}

impl CardRow {
    /// A row.
    pub fn new(label: impl Into<String>, value: impl Into<String>, tone: CardTone) -> CardRow {
        CardRow {
            label: label.into(),
            value: value.into(),
            tone,
        }
    }
}
