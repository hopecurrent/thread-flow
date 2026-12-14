// SPDX-License-Identifier: LicenseRef-Proprietary
//! The view of one weave (`specs/11-weaves.md`, section 2.7): its `why`, its
//! start, and each state in the order written, with the records the running
//! weave holds in it. Nothing here is kept: the view is what the running
//! weave last answered (`WEAVE-record-outside`).
//!
//! Building it asks the port once for the weave as written and once for the
//! records of each state of the reading, in order, and stops at the first
//! call that fails. No state is named here: every state comes from the
//! reading (`WEAVE-no-names`), and every word of the weave goes into the
//! view as text (`WEAVE-shown-as-text`).

use crate::resources::WeaveBody;
use crate::weave_reading::{self, Reading, Rest, State};
use thread_flow_ports::weave::{Reason, Record, Running};
use thread_flow_ports::{Weave, WeaveError};
use thread_flow_protocol::{RestName, WEAVE_RECORDS, WeaveRecordRow, WeaveStateRow, WeaveView};

/// The `Weave` view of `weave` (`WEAVE-view`, `WEAVE-view-bounds`). When the
/// running weave does not answer, or its weave does not read, the view holds
/// the id, the name and the reason, and no state (`WEAVE-view-trouble`).
/// Why Thread Flow did not start a weave is the caller's to add
/// (`WEAVE-runs-fault`).
#[must_use]
pub fn view(port: &dyn Weave, weave: &WeaveBody) -> WeaveView {
    match states(port, weave) {
        Ok((reading, states)) => WeaveView {
            id: weave.id.clone(),
            name: weave.name.clone(),
            why: reading.why().map(str::to_owned),
            start: Some(reading.start().to_owned()),
            states,
            trouble: None,
            fault: None,
        },
        Err(trouble) => WeaveView {
            id: weave.id.clone(),
            name: weave.name.clone(),
            why: None,
            start: None,
            states: Vec::new(),
            trouble: Some(trouble),
            fault: None,
        },
    }
}

/// The reading and each state's row, or the words for the first call that
/// failed or for the reading's refusal. The reading holds at most 1,000
/// states (`WEAVE-read-refuse`), so the view does too.
fn states(port: &dyn Weave, weave: &WeaveBody) -> Result<(Reading, Vec<WeaveStateRow>), String> {
    let at = crate::weaves::running(weave);
    let written = port.weave(&at).map_err(not_answered)?;
    let reading =
        weave_reading::read(&written).map_err(|err| format!("the weave cannot be read: {err}"))?;
    let rows = reading
        .states()
        .iter()
        .map(|state| state_row(port, &at, state))
        .collect::<Result<Vec<_>, WeaveError>>()
        .map_err(not_answered)?;
    Ok((reading, rows))
}

/// The words for a call the running weave did not answer.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the shape `map_err` hands an error in"
)]
fn not_answered(err: WeaveError) -> String {
    format!("the weave did not answer: {err}")
}

/// One state's row: what the reading says of it, and the records the running
/// weave holds in it. A state whose records are over the port's largest size
/// holds none and says it has more (`WEAVE-view-bounds`); a state the running
/// weave says it does not have holds none (`WEAVE-view`).
fn state_row(port: &dyn Weave, at: &Running, state: &State) -> Result<WeaveStateRow, WeaveError> {
    let (records, more) = match port.records(at, state.name()) {
        Ok(records) => {
            let more = records.len() > WEAVE_RECORDS;
            (records, more)
        }
        Err(err) if err.reason() == Reason::TooLarge => (Vec::new(), true),
        Err(err) if err.reason() == Reason::NoSuchState => (Vec::new(), false),
        Err(err) => return Err(err),
    };
    Ok(WeaveStateRow {
        name: state.name().to_owned(),
        why: state.why().map(str::to_owned),
        rest: state.rest().map(rest_name),
        records: records.iter().take(WEAVE_RECORDS).map(record_row).collect(),
        more,
    })
}

/// One record's row: its id and the time it entered the state, and never its
/// fields.
fn record_row(record: &Record) -> WeaveRecordRow {
    WeaveRecordRow {
        id: record.id.clone(),
        since: humantime::format_rfc3339_seconds(record.since).to_string(),
    }
}

/// The protocol's word for a kind of rest.
pub(crate) fn rest_name(rest: Rest) -> RestName {
    match rest {
        Rest::Finished => RestName::Finished,
        Rest::Failed => RestName::Failed,
        Rest::Returned => RestName::Returned,
        Rest::Forwarded => RestName::Forwarded,
    }
}
