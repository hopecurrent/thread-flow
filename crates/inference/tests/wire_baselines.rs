// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Baselines of the wire: each call in `tests/calls/` goes to every host
//! thread-flow ships, and the request each host would be sent, its address,
//! its headers with the key left out, and its body, is kept as a snapshot,
//! or the reason the host refused the call before sending. A change in what
//! goes to a model host is a diff a person reviews (`cargo insta review`).

use rstest::rstest;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thread_flow_inference::profiles;
use thread_flow_inference::{Adapters, Call, Providers, Recorded, Stop};

/// An answer every chat host's adapter reads.
const ANSWER: &str = include_str!("recordings/openrouter-answer.json");

/// What one host would be sent for `call`, or why it sent nothing.
fn sent_to(profile: &thread_flow_inference::Profile, call: &Call) -> Value {
    let wire = Arc::new(Recorded::answering(200, ANSWER));
    let keys = BTreeMap::from([(profile.name.clone(), String::from("sk-baseline"))]);
    let adapters = Adapters::new(wire.clone(), vec![profile.clone()], keys);
    let mut call = call.clone();
    call.model.profile.clone_from(&profile.name);
    let answered = futures::executor::block_on(adapters.call(call, Stop::new()));
    match wire.sent().first() {
        Some(request) => json!({
            "url": request.url,
            "headers": request
                .headers
                .iter()
                .filter(|(name, _)| name != "authorization")
                .collect::<Vec<_>>(),
            "body": serde_json::from_str::<Value>(&request.body).unwrap_or(Value::String(request.body.clone())),
        }),
        None => json!({ "refused": format!("{:?}", answered.err()) }),
    }
}

#[rstest]
fn each_call_goes_to_each_host_as_kept(#[files("tests/calls/*.json")] file: PathBuf) {
    let name = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("a name");
    let call: Call = serde_json::from_str(&std::fs::read_to_string(&file).expect("the call"))
        .expect("the call reads");
    let hosts: BTreeMap<String, Value> = profiles::all()
        .expect("every shipped profile reads")
        .iter()
        .map(|profile| (profile.name.clone(), sent_to(profile, &call)))
        .collect();
    insta::with_settings!({ snapshot_path => Path::new("calls").join("baselines"), prepend_module_to_snapshot => false }, {
        insta::assert_json_snapshot!(name, hosts);
    });
}
