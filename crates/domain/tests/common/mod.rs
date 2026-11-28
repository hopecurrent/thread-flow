// SPDX-License-Identifier: LicenseRef-Proprietary
//! Builders for the commitment tests (the spec's `T-builder`): every default
//! filled in, and an override for what a test is about.

use thread_flow_domain::commitment::{Commitment, Move, Party, Terms, What};

/// Terms with every default filled in: what is given, by when is none.
pub fn terms(what: &str) -> Terms {
    Terms {
        what: What::new(what).expect("a short what"),
        by: None,
    }
}

/// A commitment on `what`, walked along the main line to accepted.
pub fn accepted(what: &str) -> Commitment {
    let mut c = Commitment::request(terms(what));
    [
        (Party::Performer, Move::Promise),
        (Party::Performer, Move::ReportDone),
        (Party::Requester, Move::Accept),
    ]
    .into_iter()
    .for_each(|(by, mv)| {
        c.make(by, mv).expect("the main line");
    });
    c
}
