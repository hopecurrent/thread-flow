// SPDX-License-Identifier: LicenseRef-Proprietary
//! The roles an undertaking defines: a named part in its orchestration, with
//! its needs, the part it performs, and its rules. The undertaking
//! holds its roles; the core holds none. Rules belong to the role and the
//! undertaking, never to a character.

/// A role: a named part in an undertaking's orchestration.
///
/// Thread Flow is an undertaking, so these are thread-flow's own roles. The
/// core holds no role of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// Shapes a task with the person by conversation.
    CardMaker,
    /// Does a task's work.
    Doer,
    /// Answers the question on a task.
    Explainer,
    /// Says what matters now, the legal move, and what waits.
    Dealer,
}

impl Role {
    /// Every role thread-flow defines, in a steady order.
    pub const ALL: [Role; 4] = [Role::CardMaker, Role::Doer, Role::Explainer, Role::Dealer];

    /// The role's name, as the undertaking and the screens say it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Role::CardMaker => "card maker",
            Role::Doer => "doer",
            Role::Explainer => "explainer",
            Role::Dealer => "dealer",
        }
    }

    /// What the role does, in one sentence.
    #[must_use]
    pub fn work(self) -> &'static str {
        match self {
            Role::CardMaker => "shapes a task with the person by conversation",
            Role::Doer => "does a task's work",
            Role::Explainer => "answers the question on a task",
            Role::Dealer => "says what matters now, the legal move, and what waits",
        }
    }

    /// The rules the role keeps. The core checks every action against them,
    /// and they belong to the role and the undertaking, never to a character.
    #[must_use]
    pub fn rules(self) -> &'static [&'static str] {
        match self {
            Role::CardMaker => &["draft and ask; the person keeps or undoes the task"],
            Role::Doer => &["work only on the task's files, and report the result"],
            Role::Explainer => &["read only; explain, and change nothing"],
            Role::Dealer => &["read only; advise, and never move, merge, or accept"],
        }
    }

    /// What the role needs of the character that fills it: the capabilities a
    /// character's own capabilities must cover.
    #[must_use]
    pub fn needs(self) -> &'static [&'static str] {
        match self {
            Role::CardMaker => &["draft", "ask", "ready"],
            Role::Doer => &["read", "edit", "write", "run"],
            Role::Explainer => &["read"],
            Role::Dealer => &["dispatch", "delegate"],
        }
    }
}
