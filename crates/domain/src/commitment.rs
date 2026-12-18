// SPDX-License-Identifier: LicenseRef-Proprietary
//! A commitment: its states, who may move it from each, what a timer does, and
//! its terms. A state machine after the language/action field's conversation
//! for action (Winograd and Flores).

use std::error::Error;
use std::fmt;
use std::time::SystemTime;

/// The largest *what*, in bytes of UTF-8.
pub const WHAT_MAX_BYTES: usize = 1000;

/// Where a commitment stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// Being shaped by the requester, before it is asked of anyone.
    /// Only the requester's moves leave it.
    Draft,
    /// Asked for; the performer has not answered.
    Requested,
    /// The performer offered other terms; the requester has not answered.
    Countered,
    /// The performer promised it.
    Promised,
    /// The performer says it is done; the requester has not answered.
    ReportedDone,
    /// The requester accepted the work. It ends the commitment.
    Accepted,
    /// The performer said no. It ends the commitment.
    Declined,
    /// The requester took the request back. It ends the commitment.
    Withdrawn,
    /// The performer gave up a promise. It ends the commitment.
    Released,
    /// A timer ran out before it ended (`C-timer-no`). It ends the commitment.
    Lapsed,
}

/// Which side of a commitment someone is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Party {
    /// The one who asks for the work.
    Requester,
    /// The one who does the work.
    Performer,
}

/// What a party does to a commitment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Move {
    /// The performer takes the request on.
    Promise,
    /// The performer says no to the request.
    Decline,
    /// The performer offers other terms.
    Counter,
    /// The requester takes the request back.
    Withdraw,
    /// The performer gives up a promise.
    Release,
    /// The performer says the work is done.
    ReportDone,
    /// The requester takes a counter, or accepts the work.
    Accept,
    /// The requester finds the reported work not done.
    Reject,
    /// The requester asks for the work they drafted.
    Ask,
}

/// A move the table does not allow from that state, by that party.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAllowed {
    /// The state the move was tried from.
    pub from: State,
    /// Who tried it.
    pub by: Party,
    /// The move tried.
    pub mv: Move,
}

impl State {
    /// The state after `by` makes `mv`, or the refusal.
    pub fn after(self, by: Party, mv: Move) -> Result<State, NotAllowed> {
        use Move as M;
        use Party::{Performer as P, Requester as R};
        use State as S;
        match (self, by, mv) {
            (S::Draft, R, M::Ask) => Ok(S::Requested),
            (S::Draft, R, M::Withdraw) => Ok(S::Withdrawn),
            (S::Requested, P, M::Promise) => Ok(S::Promised),
            (S::Requested, P, M::Decline) => Ok(S::Declined),
            (S::Requested, P, M::Counter) => Ok(S::Countered),
            (S::Requested | S::Countered | S::Promised, R, M::Withdraw) => Ok(S::Withdrawn),
            (S::Countered, R, M::Accept) => Ok(S::Promised),
            (S::Promised, P, M::ReportDone) => Ok(S::ReportedDone),
            (S::Promised, P, M::Release) => Ok(S::Released),
            (S::ReportedDone, R, M::Accept) => Ok(S::Accepted),
            (S::ReportedDone, R, M::Reject) => Ok(S::Promised),
            (from, by, mv) => Err(NotAllowed { from, by, mv }),
        }
    }

    /// Whether the commitment has ended: no move leaves this state.
    #[must_use]
    pub fn is_ended(self) -> bool {
        matches!(
            self,
            State::Accepted | State::Declined | State::Withdrawn | State::Released | State::Lapsed
        )
    }

    /// The state a timer leaves: lapsed, or none if the commitment has ended.
    #[must_use]
    pub fn lapsed(self) -> Option<State> {
        if self.is_ended() {
            None
        } else {
            Some(State::Lapsed)
        }
    }

    fn words(self) -> &'static str {
        match self {
            State::Draft => "draft",
            State::Requested => "requested",
            State::Countered => "countered",
            State::Promised => "promised",
            State::ReportedDone => "reported done",
            State::Accepted => "accepted",
            State::Declined => "declined",
            State::Withdrawn => "withdrawn",
            State::Released => "released",
            State::Lapsed => "lapsed",
        }
    }
}

impl Party {
    fn words(self) -> &'static str {
        match self {
            Party::Requester => "requester",
            Party::Performer => "performer",
        }
    }
}

impl Move {
    fn words(self) -> &'static str {
        match self {
            Move::Promise => "promise",
            Move::Decline => "decline",
            Move::Counter => "counter",
            Move::Withdraw => "withdraw",
            Move::Release => "release",
            Move::ReportDone => "report done",
            Move::Accept => "accept",
            Move::Reject => "reject",
            Move::Ask => "ask for",
        }
    }
}

impl fmt::Display for NotAllowed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the {} may not {} a {} commitment",
            self.by.words(),
            self.mv.words(),
            self.from.words()
        )
    }
}

impl Error for NotAllowed {}

/// What is promised: text of 1 to [`WHAT_MAX_BYTES`] bytes.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct What(String);

/// Why a text cannot be a [`What`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadWhat {
    /// The text is empty.
    Empty,
    /// The text is over [`WHAT_MAX_BYTES`].
    TooLong {
        /// The text's size, in bytes.
        bytes: usize,
    },
}

impl What {
    /// The text as a what, or why it cannot be one.
    pub fn new(text: &str) -> Result<What, BadWhat> {
        match text.len() {
            0 => Err(BadWhat::Empty),
            bytes if bytes > WHAT_MAX_BYTES => Err(BadWhat::TooLong { bytes }),
            _ => Ok(What(text.to_owned())),
        }
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for What {
    type Error = BadWhat;

    fn try_from(text: String) -> Result<What, BadWhat> {
        What::new(&text)
    }
}

impl From<What> for String {
    fn from(what: What) -> String {
        what.0
    }
}

impl fmt::Display for BadWhat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadWhat::Empty => write!(f, "what is empty"),
            BadWhat::TooLong { bytes } => {
                write!(
                    f,
                    "what is {bytes} bytes, over the largest, {WHAT_MAX_BYTES}"
                )
            }
        }
    }
}

impl Error for BadWhat {}

/// A commitment's terms: what, and by when.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Terms {
    /// What is promised.
    pub what: What,
    /// When it is due, or none.
    pub by: Option<SystemTime>,
}

/// A retitle of a commitment that is not a draft: only a draft's title
/// changes (`TASK-retitle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotDraft {
    /// Where the commitment stands.
    pub state: State,
}

/// One commitment: its state, its terms, and a counter's offer while one is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commitment {
    state: State,
    terms: Terms,
    offer: Option<Terms>,
}

impl Commitment {
    /// A new draft on these terms, which nobody has been asked for yet.
    #[must_use]
    pub fn draft(terms: Terms) -> Commitment {
        Commitment {
            state: State::Draft,
            terms,
            offer: None,
        }
    }

    /// A new request on these terms.
    #[must_use]
    pub fn request(terms: Terms) -> Commitment {
        Commitment {
            state: State::Requested,
            terms,
            offer: None,
        }
    }

    /// Where it stands.
    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// The terms in force.
    #[must_use]
    pub fn terms(&self) -> &Terms {
        &self.terms
    }

    /// A counter's offer, while the requester has not answered it.
    #[must_use]
    pub fn offer(&self) -> Option<&Terms> {
        self.offer.as_ref()
    }

    /// `by` makes `mv`; a refused move changes nothing. Accepting a counter
    /// makes its offer the terms, and withdrawing drops it.
    ///
    /// # Panics
    ///
    /// On [`Move::Counter`], a bug: a counter carries terms, so it is
    /// [`Commitment::counter`].
    pub fn make(&mut self, by: Party, mv: Move) -> Result<(), NotAllowed> {
        assert!(
            mv != Move::Counter,
            "a counter carries terms: call Commitment::counter"
        );
        let next = self.state.after(by, mv)?;
        if let Some(offer) = self.offer.take()
            && mv == Move::Accept
        {
            self.terms = offer;
        }
        self.state = next;
        Ok(())
    }

    /// The performer counters with other terms; a refused counter changes
    /// nothing.
    pub fn counter(&mut self, offer: Terms) -> Result<(), NotAllowed> {
        self.state = self.state.after(Party::Performer, Move::Counter)?;
        self.offer = Some(offer);
        Ok(())
    }

    /// Puts `what` in place of the draft's title; the due time stays.
    ///
    /// # Errors
    ///
    /// [`NotDraft`] when the commitment is not a draft; nothing changes.
    pub fn retitle(&mut self, what: What) -> Result<(), NotDraft> {
        if self.state != State::Draft {
            return Err(NotDraft { state: self.state });
        }
        self.terms.what = what;
        Ok(())
    }

    /// A timer ran out: lapsed, unless it has ended, and any offer dropped.
    pub fn lapse(&mut self) {
        if let Some(state) = self.state.lapsed() {
            self.state = state;
            self.offer = None;
        }
    }
}
