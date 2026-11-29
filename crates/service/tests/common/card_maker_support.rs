// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the card maker's two test files share: the ports over the fakes, and
//! one card's view.
#![allow(
    dead_code,
    reason = "each test file uses its own part of the shared builders"
)]

use super::{FOLDER, SharedStore};
use std::path::PathBuf;
use thread_flow_ports::{DoerSource, ModelHost};
use thread_flow_protocol::{CardView, Intent, View, ViewRef};
use thread_flow_service::core::{Core, Event, Ports};
use thread_flow_service::fakes::{FakeBanty, FakeRunner, FixedClock, InPlace, MemoryFiles};
use thread_flow_testkit::folder::FakeFolders;

/// Ports over the fakes, with this store, device, host and doer sources.
pub fn ports(
    store: &SharedStore,
    files: &MemoryFiles,
    host: Box<dyn ModelHost + Send>,
    doers: Vec<Box<dyn DoerSource + Send>>,
) -> Ports {
    Ports {
        store: Box::new(store.clone()),
        clock: Box::new(FixedClock::at_the_first_build()),
        files: Box::new(files.clone()),
        banty: Box::new(FakeBanty::new()),
        host,
        source: Box::new(InPlace::new(PathBuf::from(FOLDER))),
        runner: Box::new(FakeRunner::new()),
        forge: Box::new(FakeFolders::new()),
        doers,
        probe: Box::new(thread_flow_service::fakes::FakeProbe::new()),
        mail: Box::new(thread_flow_service::fakes::FakeMail::new()),
        notify: Box::new(thread_flow_service::fakes::FakeNotify::new()),
    }
}

/// One card's view, asked of the core.
pub fn card_view(core: &mut Core, number: u64) -> CardView {
    let views = core.handle(Event::Intent(Intent::Show {
        view: ViewRef::Card { number },
    }));
    match views.into_iter().next() {
        Some(View::Card(card)) => *card,
        other => panic!("a card, not {other:?}"),
    }
}
