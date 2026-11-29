// SPDX-License-Identifier: LicenseRef-Proprietary
//! A scenario: a list of events and the device it starts on, read from JSON,
//! played into a core over the fakes. The core's baselines keep each
//! scenario's tape, and the program's keep each one's trace, so both read
//! the same files (`crates/service/tests/scenarios/`).

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Files;
use thread_flow_ports::host::{Model, Tool};
use thread_flow_service::core::{Event, Ports, Settings};
use thread_flow_service::fakes::{
    FakeBanty, FakeMail, FakeProbe, FakeRunner, FixedClock, InPlace, MemoryFiles, RecordingHost,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::Registry;

/// One scenario: what it shows, whether the core has a model, the files the
/// device holds first, and the events, in order.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// What the scenario shows, for the person who reads its baseline.
    pub about: String,
    /// Whether the core has a model.
    #[serde(default = "with_model")]
    pub model: bool,
    /// The files the device holds first, by path.
    #[serde(default)]
    pub files: BTreeMap<PathBuf, String>,
    /// The events, in order.
    pub events: Vec<Event>,
}

fn with_model() -> bool {
    true
}

impl Scenario {
    /// The scenario in `file`.
    ///
    /// # Errors
    ///
    /// A line naming the file when it cannot be read or is no scenario.
    pub fn read(file: &Path) -> Result<Scenario, String> {
        let text =
            std::fs::read_to_string(file).map_err(|err| format!("{}: {err}", file.display()))?;
        serde_json::from_str(&text).map_err(|err| format!("{}: {err}", file.display()))
    }

    /// The settings every scenario's core starts with: the character
    /// `helper`, the model `test/model` unless the scenario has none, four
    /// tools, the working folder `/work`, the data folder `/data`, and a new
    /// character's permissions.
    #[must_use]
    pub fn settings(&self) -> Settings {
        Settings {
            dealer_speaks: false,
            character: String::from("helper"),
            model: self.model.then(|| Model {
                provider: String::from("test"),
                model: String::from("model"),
            }),
            tools: vec![Tool::Read, Tool::Edit, Tool::Write, Tool::Tell],
            folder: PathBuf::from("/work"),
            data: PathBuf::from("/data"),
            permissions: Permissions::for_a_new_character(),
            registry: std::sync::Arc::new(std::sync::Mutex::new(Registry::default())),
            version: String::from("0.1.0-test"),
        }
    }

    /// Every port over the fakes, the device holding the scenario's files
    /// and the clock at the first build.
    ///
    /// # Panics
    ///
    /// When the fake device refuses a file, which it never does.
    #[must_use]
    pub fn fake_ports(&self) -> Ports {
        let mut files = MemoryFiles::new();
        for (path, text) in &self.files {
            files
                .write(path, text.as_bytes())
                .expect("the fake device takes every file");
        }
        Ports {
            store: Box::new(MemoryStore::new()),
            clock: Box::new(FixedClock::at_the_first_build()),
            files: Box::new(files),
            banty: Box::new(FakeBanty::new()),
            host: Box::new(RecordingHost::new()),
            source: Box::new(InPlace::new(PathBuf::from("/work"))),
            runner: Box::new(FakeRunner::new()),
            forge: Box::new(crate::folder::FakeFolders::new()),
            doers: Vec::new(),
            probe: Box::new(FakeProbe::new()),
            mail: Box::new(FakeMail::new()),
            notify: Box::new(thread_flow_service::fakes::FakeNotify::new()),
        }
    }
}
