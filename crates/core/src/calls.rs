// SPDX-License-Identifier: LicenseRef-Proprietary
//! The call a model request makes, named. A call names the
//! work one request does, and the model table answers each call with
//! its model. A run's model comes from the character that does the work, not
//! from the table: the character holds its capabilities and the person's
//! approval for them.
use serde::{Deserialize, Serialize};

/// The work one model request does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Call {
    /// A run of an agent on a card: the card's own work, done by a character.
    Run,
    /// A card's title, reworded from what the person said.
    Title,
    /// The answer behind a card's "?".
    Explain,
    /// Whether the card maker has enough to go on.
    Ready,
    /// The doer a card's work fits, out of those who qualify.
    DoerPick,
    /// Whether a post follows the group's rules.
    Moderate,
    /// What of a context the model does not need, taken out.
    Trim,
    /// The order of a list the person reads.
    Sort,
    /// The tuner's own work: keeping the model table from the records.
    Tune,
    /// The strategy the dispatcher works to, from what the person said.
    Dispatch,
}

/// Every call the model table answers, in the order the design names them.
/// A run's model comes from its character, so `Run` is not here; it stays on
/// [`Call`] so a store written before the character refactor still reads.
pub const ALL: [Call; 9] = [
    Call::Title,
    Call::Explain,
    Call::Ready,
    Call::DoerPick,
    Call::Moderate,
    Call::Trim,
    Call::Sort,
    Call::Tune,
    Call::Dispatch,
];

impl Call {
    /// The call's name, as the model table and the usage record write it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Call::Run => "run",
            Call::Title => "title",
            Call::Explain => "explain",
            Call::Ready => "ready",
            Call::DoerPick => "doer-pick",
            Call::Moderate => "moderate",
            Call::Trim => "trim",
            Call::Sort => "sort",
            Call::Tune => "tune",
            Call::Dispatch => "dispatch",
        }
    }
}
