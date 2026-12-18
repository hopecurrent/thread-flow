// SPDX-License-Identifier: LicenseRef-Proprietary
//! The protocol: the one contract between the core and the screens. Intents
//! come down, whole views go up, and an event says when a view changed. Every
//! type here is written once and generated into TypeScript (`C-generated-types`),
//! so the screens cannot drift.
//!
//! Roles and trust (the spec's `protocol-states-roles-and-trust`): the screens
//! send intents and trust every view; the core trusts nothing in an intent
//! beyond what [`parse_intent`] and [`LIMITS`] check, and it alone decides what
//! an intent writes. The protocol is experimental (version 1).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use thread_flow_ports::PartDraft;

/// The version of the protocol. A screen that reads another version asks the
/// person to restart.
pub const VERSION: u32 = 1;

/// The largest sizes the protocol carries (the spec's
/// `protocol-bounded-sizes`).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The largest intent, in bytes of JSON.
    pub intent_bytes: usize,
    /// The largest text a person writes, in bytes of UTF-8 (`TASK-terms`).
    pub text_bytes: usize,
    /// The most cards the list shows; the rest are counted.
    pub rows: usize,
    /// The most lines of a session's log a card shows; the rest are counted.
    pub log_lines: usize,
    /// The most faults the core keeps to show; the oldest goes first.
    pub faults: usize,
    /// The most things that want the person the rail shows; the rest are counted.
    pub attention_rows: usize,
    /// The most cards a new card may wait on.
    pub waits_on: usize,
    /// The largest idempotency key, in bytes.
    pub request_bytes: usize,
}

/// The sizes in force.
pub const LIMITS: Limits = Limits {
    intent_bytes: 16_384,
    text_bytes: 1000,
    rows: 200,
    log_lines: 200,
    faults: 32,
    attention_rows: 32,
    waits_on: 16,
    request_bytes: 64,
};

/// The longest name an intent carries, in bytes.
pub const NAME_BYTES: usize = 200;

/// The most states the `Weave` view holds (`WEAVE-view-bounds`).
pub const WEAVE_STATES: usize = 1_000;

/// The most records the `Weave` view holds for one state
/// (`WEAVE-view-bounds`).
pub const WEAVE_RECORDS: usize = 1_000;

/// A screen, named by what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ViewRef {
    /// The home screen: the one card to deal with first, and the few after it.
    Home,
    /// The cards that are not finished, what needs the person first.
    List,
    /// One card, opened.
    Card {
        /// The card's number.
        #[ts(type = "number")]
        number: u64,
    },
    /// The form that starts a new card.
    New,
    /// The help.
    Help,
    /// Providers, characters, templates, roles, and mailboxes.
    Settings,
    /// Who exists, what each can do, what is running, and why dispatch chose.
    Roster,
    /// Every thread in the connected mailboxes.
    Inbox,
    /// One email thread, opened.
    Thread {
        /// The mailbox's id.
        account: String,
        /// The thread's external id.
        id: String,
    },
    /// Every card, ended ones too, each with one status.
    Status,
    /// One weave: its states, and the records in each (`specs/11-weaves.md`,
    /// `WEAVE-view`).
    Weave {
        /// The weave's id.
        id: String,
    },
}

/// Who does a new card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum DoerChoice {
    /// The person.
    Person,
    /// The person's character.
    Character,
}

/// A move the person makes on a card (`TASK-moves`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// The person, as doer, promises the work.
    Promise,
    /// The person, as doer, declines it.
    Decline,
    /// The person, as doer, gives a promised task back.
    Release,
    /// The person, as requester, takes the request back.
    Withdraw,
    /// The person, as requester, accepts reported work or a counter.
    Accept,
    /// The person, as requester, sends reported work back.
    Reject,
}

/// The person's answer to an action the character proposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    /// The action may happen, this once.
    Allow,
    /// It may not.
    Refuse,
}

/// What a person asks for on a screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Intent {
    /// Show a screen.
    Show {
        /// Which one.
        view: ViewRef,
    },
    /// Start a new card.
    NewCard {
        /// The work, in the person's words, 1 to 1,000 bytes.
        what: String,
        /// Who does it.
        doer: DoerChoice,
        /// The cards whose results it needs.
        #[ts(type = "Array<number>")]
        waits_on: Vec<u64>,
        /// An idempotency key: a second intent with the same key adds nothing.
        request: String,
    },
    /// Make a move on a card.
    Move {
        /// The card.
        #[ts(type = "number")]
        card: u64,
        /// The move.
        action: Action,
    },
    /// Report the person's own work on a card as done, with its result.
    Report {
        /// The card.
        #[ts(type = "number")]
        card: u64,
        /// The result, 1 to 1,000 bytes.
        result: String,
    },
    /// Answer an action the character proposed.
    Decide {
        /// The card whose character asked.
        #[ts(type = "number")]
        card: u64,
        /// The question's id, from the card's view.
        ask: String,
        /// The answer.
        decision: Decision,
    },
    /// Stop the character working on a card.
    Stop {
        /// The card.
        #[ts(type = "number")]
        card: u64,
    },
    /// Put these scripts in place of a card's scripts.
    SetScripts {
        /// The card.
        #[ts(type = "number")]
        card: u64,
        /// The scripts.
        scripts: Vec<ScriptView>,
    },
    /// Ask a model to explain a card: what it holds, why it exists, where it
    /// stands, and what happens next. The answer is kept in the card's session.
    Explain {
        /// The card.
        #[ts(type = "number")]
        card: u64,
    },
    /// Ask the dealer what matters now, which move is legal, and what waits.
    /// It reads the board and writes nothing.
    Advise,
    /// Say something to the card maker. With no card, a new card is made as
    /// a draft and the answer goes to it; with a card in draft, the words
    /// continue that card's conversation. Either way the card maker answers.
    Say {
        /// The draft the words continue, or none to make a new card.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        card: Option<u64>,
        /// The person's words, 1 to 1,000 bytes.
        text: String,
        /// An idempotency key: a second intent with the same key adds
        /// nothing and starts nothing.
        request: String,
    },
    /// Choose the doer of a draft, in place of the one suggested.
    PickDoer {
        /// The draft.
        #[ts(type = "number")]
        card: u64,
        /// The doer chosen.
        doer: DoerPick,
    },
    /// Try a card's work again after its run failed: a new card with the same
    /// work, its doer and its brief, part of the same card the failure was
    /// part of, and started at once where a character may.
    Retry {
        /// The card whose run failed.
        #[ts(type = "number")]
        card: u64,
    },
    /// Leave the card for later: it goes to the end of the order, as the
    /// person's own priority, one below the lowest any card holds
    /// (`C-pass-keys`).
    Later {
        /// The card.
        #[ts(type = "number")]
        card: u64,
    },
    /// Answer the question a card's character stopped on. The character starts
    /// again with the answer. For a card whose record came back from a
    /// weave, the answer goes to the weave as one patch of that record
    /// (`WEAVE-answer`).
    Answer {
        /// The card whose character, or whose returned record, asked.
        #[ts(type = "number")]
        card: u64,
        /// The person's answer, 1 to 1,000 bytes.
        text: String,
        /// An idempotency key: a second intent with the same key answers
        /// nothing.
        request: String,
    },
    /// Agree the read-back of a draft: the card goes to the doer chosen, or
    /// the one suggested, or waits with none.
    AddDraft {
        /// The draft.
        #[ts(type = "number")]
        card: u64,
    },
    /// Make a card from one email thread: the card maker reads the thread's
    /// messages and drafts the work, which the person edits and adds.
    FromThread {
        /// The mailbox's id.
        account: String,
        /// The thread's external id.
        id: String,
        /// An idempotency key: a second intent with the same key makes
        /// nothing.
        request: String,
    },
    /// Change a provider, a character, a mailbox, or a role.
    Settings {
        /// What to change or test.
        op: SettingsOp,
    },
    /// Send a card's words down to a weave as one record
    /// (`WEAVE-send-intent`): the card is given to the weave as it is given
    /// to a character.
    SendToWeave {
        /// The card.
        #[ts(type = "number")]
        card: u64,
        /// The weave's id, from the Settings view.
        weave: String,
    },
}

/// How a mailbox is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum MailboxKind {
    /// A Maildir folder on this device.
    Maildir,
    /// An IMAP host.
    Imap,
}

/// One mailbox as the person adds or edits it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MailboxInput {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub label: String,
    /// The address it belongs to.
    pub address: String,
    /// How it is reached.
    pub kind: MailboxKind,
    /// The Maildir folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// The IMAP host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub host: Option<String>,
    /// The IMAP port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub port: Option<u16>,
    /// The IMAP user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user: Option<String>,
    /// The environment variable holding the IMAP password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key_env: Option<String>,
    /// The folder to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// Whether the person allows it.
    pub enabled: bool,
}

/// One mailbox in the Settings view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MailboxRow {
    /// Its id.
    pub id: String,
    /// Its name.
    pub label: String,
    /// Its address.
    pub address: String,
    /// How it is reached.
    pub kind: MailboxKind,
    /// The Maildir folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// The IMAP host.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub host: Option<String>,
    /// The IMAP port.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub port: Option<u16>,
    /// The IMAP user.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user: Option<String>,
    /// The key variable.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key_env: Option<String>,
    /// The folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// Whether it is allowed.
    pub enabled: bool,
}

/// Where a provider profile or character came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum SourceName {
    /// Shipped with the program.
    Builtin,
    /// The person's own.
    User,
}

/// One role in the orchestration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum RoleName {
    /// Shapes a card by conversation.
    CardMaker,
    /// Does a card's work.
    Doer,
    /// Explains a card.
    Explainer,
    /// Says what matters now and what waits.
    Dealer,
}

/// A provider profile as the person adds or edits it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInput {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub label: String,
    /// Where the host is.
    pub base_url: String,
    /// The environment variables a key may come from.
    #[serde(default)]
    pub key_env: Vec<String>,
    /// The environment variables its address may come from.
    #[serde(default)]
    pub base_env: Vec<String>,
    /// The model ids it serves, or none for any.
    #[serde(default)]
    pub models: Vec<String>,
    /// Whether it is hosted.
    pub hosted: bool,
    /// Whether the person allows it.
    pub enabled: bool,
}

/// A character as the person edits it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CharacterInput {
    /// Its stable id.
    pub id: String,
    /// The name a card's doer carries.
    pub name: String,
    /// The provider profile it uses.
    pub provider: String,
    /// The model it uses.
    pub model: String,
    /// The instructions for its runs.
    pub prompt: String,
    /// What it can do.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The tools its runs may use, by name.
    #[serde(default)]
    pub tools: Vec<String>,
    /// The permissions its runs start with.
    #[serde(default)]
    pub permissions: Vec<PermissionRow>,
    /// Whether the person allows it.
    pub enabled: bool,
}

/// That Thread Flow runs a weave itself, and how (`specs/11-weaves.md`,
/// `WEAVE-runs`): the weave's file on this device, and the port the running
/// weave answers at on loopback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveRuns {
    /// The weave's file: an absolute path on this device to a `.stol.json`
    /// file.
    pub file: String,
    /// The port, 1 to 65535.
    pub port: u16,
}

/// One setting of a weave: the name its process is given, and where the
/// value comes from (`specs/11-weaves.md`, `WEAVE-env`). A secret is named by
/// its variable, and its value is never here (`WEAVE-token`). A kind of value
/// the program fills in by itself is one more variant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WeaveSettingRow {
    /// Text the person typed.
    Typed {
        /// The variable's name in the process's environment.
        name: String,
        /// What the person typed.
        value: String,
    },
    /// A secret, read from the store a provider's key is read from.
    Secret {
        /// The variable's name in the process's environment.
        name: String,
        /// The name of the variable that holds the secret in the store.
        variable: String,
    },
    /// The address of the model this app uses, which the program fills in
    /// when it starts the weave, for a model on this device only
    /// (`WEAVE-start-env-model`). It carries no value.
    #[serde(rename = "model_address")]
    ModelAddress {
        /// The variable's name in the process's environment.
        name: String,
    },
    /// The name of the model this app uses, which the program fills in when
    /// it starts the weave, for a model on this device only
    /// (`WEAVE-start-env-model`). It carries no value.
    #[serde(rename = "model_name")]
    ModelName {
        /// The variable's name in the process's environment.
        name: String,
    },
}

/// One weave as the person adds it (`specs/11-weaves.md`, `WEAVE-settings`).
/// It names the variable that holds the token and never the token
/// (`WEAVE-token`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveInput {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The `http` or `https` URL the running weave answers at. For a weave
    /// with `runs` it is derived, loopback at the port, and what is written
    /// here is not read (`WEAVE-runs`).
    pub address: String,
    /// The environment variable that holds the token; none for a running
    /// weave that asks no token.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub token_env: Option<String>,
    /// That Thread Flow runs the weave, with its file and its port; none for
    /// a weave somebody else started (`WEAVE-runs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runs: Option<WeaveRuns>,
    /// The settings its process is given, in the person's order; none from a
    /// client older than settings (`WEAVE-env`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<WeaveSettingRow>,
}

/// One folder as the person adds it (`specs/06-resources.md`, `FOLD-body`).
/// The rest of the body takes its defaults: no remote, the person's accept
/// as the merge policy, and a day's patience.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FolderInput {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The folder's own location: a path on this device.
    pub path: String,
    /// The folder's default branch.
    pub branch: String,
    /// The gate's words: a `build` script's command line (`TASK-scripts`).
    pub gate: Vec<String>,
    /// Where the folder's card places live; none for a folder that hosts no
    /// place.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub place_root: Option<String>,
}

/// One settings change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SettingsOp {
    /// Add one of the person's providers.
    AddProvider {
        /// The profile.
        profile: ProviderInput,
    },
    /// Replace one of the person's providers.
    UpdateProvider {
        /// The profile.
        profile: ProviderInput,
    },
    /// Remove one of the person's providers.
    RemoveProvider {
        /// Its id.
        id: String,
    },
    /// Test one provider.
    TestProvider {
        /// Its id.
        id: String,
    },
    /// Clone a template into a character.
    CloneCharacter {
        /// The template id.
        template: String,
        /// The new character's id.
        id: String,
        /// The new character's name.
        name: String,
        /// The provider profile it uses.
        provider: String,
        /// The model it uses.
        model: String,
    },
    /// Replace one of the person's characters.
    UpdateCharacter {
        /// The character.
        character: CharacterInput,
    },
    /// Remove one of the person's characters.
    RemoveCharacter {
        /// Its id.
        id: String,
    },
    /// Add one of the person's mailboxes.
    AddMailbox {
        /// The mailbox.
        mailbox: MailboxInput,
    },
    /// Replace one of the person's mailboxes.
    UpdateMailbox {
        /// The mailbox.
        mailbox: MailboxInput,
    },
    /// Remove one of the person's mailboxes.
    RemoveMailbox {
        /// Its id.
        id: String,
    },
    /// Test one mailbox.
    TestMailbox {
        /// Its id.
        id: String,
    },
    /// Add one of the person's weaves.
    AddWeave {
        /// The weave.
        weave: WeaveInput,
    },
    /// Test one weave.
    TestWeave {
        /// Its id.
        id: String,
    },
    /// Remove one of the person's weaves.
    RemoveWeave {
        /// Its id.
        id: String,
    },
    /// Add one of the person's folders.
    AddFolder {
        /// The folder.
        folder: FolderInput,
    },
    /// Remove one of the person's folders.
    RemoveFolder {
        /// Its id.
        id: String,
    },
    /// Put this gate and these local scripts in place of a folder's
    /// (`FOLD-scripts`).
    SetFolderScripts {
        /// The folder's id.
        id: String,
        /// The gate's words: the folder's one `build` script.
        gate: Vec<String>,
        /// The folder's local scripts, each of kind `local`.
        scripts: Vec<ScriptView>,
    },
    /// Assign a character to a role.
    AssignRole {
        /// The role.
        role: RoleName,
        /// The character's name.
        character: String,
    },
}

/// A provider test result as the screen reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestView {
    /// Whether the host answered.
    pub ok: bool,
    /// What the test said.
    pub text: String,
    /// When it ran.
    pub at: String,
}

/// One provider in the Settings view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRow {
    /// Its id.
    pub id: String,
    /// Its label.
    pub label: String,
    /// Where it is.
    pub base_url: String,
    /// Its key variables.
    pub key_env: Vec<String>,
    /// Its address variables.
    pub base_env: Vec<String>,
    /// Its models.
    pub models: Vec<String>,
    /// Whether it is hosted.
    pub hosted: bool,
    /// Whether it is allowed.
    pub enabled: bool,
    /// Built in or the person's.
    pub source: SourceName,
    /// Its last test.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_test: Option<ProviderTestView>,
}

/// One template in the Settings view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRow {
    /// Its id.
    pub id: String,
    /// Its version.
    pub version: u32,
    /// Its name.
    pub name: String,
    /// What it can do.
    pub capabilities: Vec<String>,
}

/// One character in the Settings view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CharacterRow {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its provider id.
    pub provider: String,
    /// Its model.
    pub model: String,
    /// Its prompt.
    pub prompt: String,
    /// What it can do.
    pub capabilities: Vec<String>,
    /// Its tools, by name.
    pub tools: Vec<String>,
    /// Its permissions.
    pub permissions: Vec<PermissionRow>,
    /// Whether it is allowed.
    pub enabled: bool,
    /// The template it came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template: Option<String>,
    /// The roles it fills.
    pub roles: Vec<RoleName>,
}

/// One role in the Settings view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RoleRow {
    /// The role.
    pub role: RoleName,
    /// The character it names, when one is named.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub character: Option<String>,
}

/// The result of a weave's last test as the screen reads it
/// (`specs/11-weaves.md`, `WEAVE-settings`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveTestView {
    /// Whether the running weave answered.
    pub ok: bool,
    /// What the test said.
    pub text: String,
    /// When it ran.
    pub at: String,
}

/// One weave in the Settings view (`specs/11-weaves.md`, `WEAVE-settings`).
/// It names the variable that holds the token and never the token
/// (`WEAVE-token`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveRow {
    /// Its id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The `http` or `https` URL the running weave answers at.
    pub address: String,
    /// The environment variable that holds the token; none for a running
    /// weave that asks no token.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub token_env: Option<String>,
    /// The result of its last test; none when it was not tested since the
    /// server started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_test: Option<WeaveTestView>,
    /// That Thread Flow runs the weave, with its file and its port; none for
    /// a weave somebody else started (`WEAVE-runs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runs: Option<WeaveRuns>,
    /// Why Thread Flow did not start the weave, as plain text; none when it
    /// runs, or when Thread Flow does not run it (`WEAVE-runs-fault`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fault: Option<String>,
    /// Its settings, in the person's order, a secret by its variable and
    /// never its value (`WEAVE-env`); none for a weave with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<WeaveSettingRow>,
}

/// How a record held in a state has come to rest, in a weave's own word
/// (`specs/11-weaves.md`, `WEAVE-read-rest`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum RestName {
    /// The record's work is done.
    Finished,
    /// The record's work went wrong.
    Failed,
    /// The record came back to whoever sent it, with a question.
    Returned,
    /// The record goes on to somewhere else.
    Forwarded,
}

/// One record held in a state of a weave, in the `Weave` view: its id and
/// the time it entered the state, and never its fields (`WEAVE-view`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveRecordRow {
    /// The id the running weave holds the record under.
    pub id: String,
    /// When the record entered the state.
    pub since: String,
}

/// One state of a weave in the `Weave` view (`WEAVE-view`,
/// `WEAVE-view-bounds`). Its name and its `why` are the weave's words, shown
/// as text only (`WEAVE-shown-as-text`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveStateRow {
    /// The state's name.
    pub name: String,
    /// The weave's sentence on what the state is for; none when it says none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub why: Option<String>,
    /// How a record held here has come to rest; none when the state says none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rest: Option<RestName>,
    /// The records held in the state, in the order each was first held: at
    /// most [`WEAVE_RECORDS`].
    pub records: Vec<WeaveRecordRow>,
    /// Whether the state holds more records than `records` shows.
    pub more: bool,
}

/// One weave, opened (`WEAVE-view`): what the running weave last answered,
/// as a whole snapshot. When the running weave did not answer, or its weave
/// did not read, the view holds the id, the name and `trouble`, and no state
/// (`WEAVE-view-trouble`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WeaveView {
    /// The weave's id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The weave's sentence on what it is for; none when it says none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub why: Option<String>,
    /// The name of the state a record starts in; none in trouble.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start: Option<String>,
    /// Each state, in the order the weave writes them: at most
    /// [`WEAVE_STATES`].
    pub states: Vec<WeaveStateRow>,
    /// Why the view holds no state: the running weave did not answer, or its
    /// weave did not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trouble: Option<String>,
    /// Why Thread Flow did not start the weave, as plain text; none when it
    /// runs, or when Thread Flow does not run it (`WEAVE-runs-fault`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fault: Option<String>,
}

/// One folder in the Settings view (`specs/06-resources.md`, `SET-view`,
/// `FOLD-body`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FolderRow {
    /// Its id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The folder's own location: a path on this device.
    pub path: String,
    /// The folder's default branch.
    pub branch: String,
    /// The gate's words: the `build` script a card's work must pass.
    pub gate: Vec<String>,
    /// The folder's local scripts, which a run in one of its card's places
    /// may start by name (`FOLD-scripts`).
    pub scripts: Vec<ScriptView>,
    /// Where the folder's card places live; none for a folder that hosts no
    /// place.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub place_root: Option<String>,
}

/// The Settings screen: every provider, template, character, role, mailbox,
/// weave, and folder (`SET-view`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    /// The providers, built in and the person's.
    pub providers: Vec<ProviderRow>,
    /// The built-in templates.
    pub templates: Vec<TemplateRow>,
    /// The person's characters.
    pub characters: Vec<CharacterRow>,
    /// The role assignments.
    pub roles: Vec<RoleRow>,
    /// The person's mailboxes.
    pub mailboxes: Vec<MailboxRow>,
    /// The person's weaves, in name order.
    pub weaves: Vec<WeaveRow>,
    /// The person's folders, in name order.
    pub folders: Vec<FolderRow>,
    /// What wants the person now, which the rail shows.
    pub attention: AttentionView,
}

/// The roster: who exists, what each can do, what is running, and why the
/// last choice was made (`DSP-roster`, ADR 0012).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RosterView {
    /// Every doer the cast knows now.
    pub doers: Vec<RosterDoer>,
    /// Every card that has an assignment which is not blocked.
    pub cards: Vec<RosterCard>,
    /// Every card no candidate can do, each once, with the unmet need named.
    pub blocked: Vec<BlockedCard>,
    /// The last choice dispatch made, with its reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last: Option<RosterChoice>,
    /// What wants the person now, which the rail shows.
    pub attention: AttentionView,
}

/// One doer in the roster: who, what it can do, and what it runs now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RosterDoer {
    /// Who it is.
    pub who: Who,
    /// What it says it can do.
    pub capabilities: Vec<String>,
    /// Whether it is free now.
    pub free_now: bool,
    /// What it costs, as the person reads it. Empty when the price is unknown.
    pub cost: String,
    /// The cards it runs now, by number.
    #[ts(type = "Array<number>")]
    pub running: Vec<u64>,
}

/// One card with an assignment, as the roster shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RosterCard {
    /// The card's number.
    #[ts(type = "number")]
    pub number: u64,
    /// Its work.
    pub what: String,
    /// Who owns it.
    pub doer: Who,
    /// Where its assignment stands: offered, claimed, running, waiting,
    /// finished, failed, or released.
    pub state: String,
    /// The rule that chose it.
    pub reason: String,
}

/// A card no candidate can do, with the need nobody met.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BlockedCard {
    /// The card's number.
    #[ts(type = "number")]
    pub number: u64,
    /// Its work.
    pub what: String,
    /// The reason dispatch could not fill it (`DSP-blocked`).
    pub reason: String,
    /// The doers that did not meet the needs, each with the first it missed.
    pub filtered: Vec<FilteredDoer>,
}

/// The last choice dispatch made, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RosterChoice {
    /// The card it chose for.
    #[ts(type = "number")]
    pub card: u64,
    /// Who it chose.
    pub doer: Who,
    /// The rule that chose it.
    pub reason: String,
}

/// A doer the person picks for a draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DoerPick {
    /// The person.
    Person,
    /// One of the person's characters.
    Character {
        /// The character's name, as the doers list it.
        name: String,
    },
    /// No doer yet.
    Nobody,
}

/// The person or a character.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Who {
    /// The person.
    Person,
    /// One of the person's characters.
    Character {
        /// The character's name.
        name: String,
    },
    /// No one: the card has no doer.
    Nobody,
}

/// A task's state (`TASK-states`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[allow(
    missing_docs,
    reason = "the ten states of TASK-states, named as the spec names them"
)]
pub enum StateName {
    Draft,
    Requested,
    Countered,
    Promised,
    ReportedDone,
    Accepted,
    Declined,
    Withdrawn,
    Released,
    Lapsed,
}

/// What a card needs from the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Owed {
    /// The person does the task: an answer, or the work.
    Answer,
    /// The work is reported done, and the person's yes checks it.
    YesToWork,
    /// The doer offered other terms.
    YesToTerms,
    /// The character proposed an action and waits for a yes or a no.
    YesToAction,
    /// The card waits on a person, or past its deadline (`ASG-wait`).
    Wait,
}

/// Whether a card's work can start (`TASK-ready`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Readiness {
    /// Nothing it waits on is unfinished.
    Ready,
    /// It waits on a card that is not accepted yet.
    Waits,
    /// It has ended.
    Ended,
}

/// What the character is doing on a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// No character is at work on it.
    Idle,
    /// It is the character's and will start when a character is free.
    Queued,
    /// The character is at work.
    Working,
    /// The character proposed an action and waits for the person.
    Asks,
    /// No model is set, so no character can start.
    NoModel,
    /// The program that runs the model is not up; the core is restarting it.
    HostDown,
}

/// One card in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CardRow {
    /// The card's number.
    #[ts(type = "number")]
    pub number: u64,
    /// The work.
    pub what: String,
    /// Its state.
    pub state: StateName,
    /// Who does it.
    pub doer: Who,
    /// What it needs from the person, when it needs anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub owed: Option<Owed>,
    /// Whether its work can start.
    pub ready: Readiness,
    /// How many unfinished cards wait on it (`TASK-waiting`).
    #[ts(type = "number")]
    pub waiting: u64,
    /// What the character is doing on it.
    pub run: RunState,
    /// How many cards wait for a character ahead of this one, when it waits
    /// for one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub queued_ahead: Option<u64>,
}

/// The rule that put a card in the dealer's advice (`DEAL-rules`).
pub const ATTN_ANSWER: &str = "ATTN-answer";
/// The person's yes checks the work the card reports.
pub const ATTN_ACCEPT: &str = "ATTN-accept";
/// The card's doer offered other terms the person answers.
pub const ATTN_COUNTER: &str = "ATTN-counter";
/// A wait ended and woke the card into attention.
pub const ATTN_WAIT_ENDED: &str = "ATTN-wait-ended";
/// The card waits past its deadline with no next check.
pub const ATTN_WAIT_EXPIRED: &str = "ATTN-wait-expired";
/// No doer in the cast can take the card, or its gate ended red.
pub const ATTN_BLOCKED: &str = "ATTN-blocked";
/// The card has waited longer than its repository's patience.
pub const ATTN_STUCK: &str = "ATTN-stuck";
/// The card's character stopped on a question.
pub const ATTN_QUESTION: &str = "ATTN-question";
/// The card's character proposed an action for the person to answer.
pub const ATTN_ACTION: &str = "ATTN-action";
/// The card's last run failed, and the person decides what happens next.
pub const ATTN_FAILED: &str = "ATTN-failed";

/// Every rule id a notice may name, so a wrapper can check one it reads.
pub const ATTENTION_RULES: [&str; 10] = [
    ATTN_ANSWER,
    ATTN_ACCEPT,
    ATTN_COUNTER,
    ATTN_WAIT_ENDED,
    ATTN_WAIT_EXPIRED,
    ATTN_BLOCKED,
    ATTN_STUCK,
    ATTN_QUESTION,
    ATTN_ACTION,
    ATTN_FAILED,
];

/// What a card waits on, when the dealer offers no move for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AdviceWait {
    /// Which of the three cases it is.
    pub on: WaitName,
    /// Who or what it waits on.
    pub what: String,
    /// When the wait is due, RFC 3339 in UTC, when it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub until: Option<String>,
}

impl AdviceWait {
    /// When the wait is due, RFC 3339 in UTC, when it is.
    #[must_use]
    pub fn deadline(&self) -> Option<&str> {
        self.until.as_deref()
    }
}

/// The places that are equally important with an advice row's, as
/// `needs::shown` gives them: a half-open range of places in the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AdviceTie {
    /// The first place in the group.
    #[ts(type = "number")]
    pub start: u64,
    /// One past the last place in the group.
    #[ts(type = "number")]
    pub end: u64,
}

impl AdviceTie {
    /// Whether the group holds no place.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

/// One card the dealer advises on, in the order the person should deal with
/// it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AdviceRow {
    /// The card's place in `by_priority`, counted from 0.
    #[ts(type = "number")]
    pub order: u64,
    /// The card's number.
    #[ts(type = "number")]
    pub card: u64,
    /// The work.
    pub what: String,
    /// The one move the person may make now, from `cards::actions`; none when
    /// the card waits or needs nothing yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<Action>,
    /// The rule that put the card here, one of the `ATTN-*` ids.
    pub rule: String,
    /// What it waits on, when it offers no move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wait: Option<AdviceWait>,
    /// The places that are equally important with this one.
    pub tie: AdviceTie,
}

impl AdviceRow {
    /// The card's place in `by_priority`, counted from 0.
    #[must_use]
    pub fn place(&self) -> u64 {
        self.order
    }
}

/// What the dealer says about the board: the order, each card's legal move or
/// wait, and, when a model is allowed, one sentence beside it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AdviceView {
    /// The cards, the one to deal with first first.
    pub rows: Vec<AdviceRow>,
    /// One sentence about the top card, when the model supplied it. It never
    /// changes the order, a move, or a rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sentence: Option<String>,
}

impl AdviceView {
    /// The card to deal with first, when the advice names one.
    #[must_use]
    pub fn top(&self) -> Option<&AdviceRow> {
        self.rows.first()
    }
}

/// The list of cards: what needs the person first, then the rest that is not
/// finished, in the core's order (`TASK-order`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ListView {
    /// The cards shown, [`Limits::rows`] at most.
    pub cards: Vec<CardRow>,
    /// How many unfinished cards the list leaves out.
    #[ts(type = "number")]
    pub more: u64,
    /// How many cards have ended, which the list never shows.
    #[ts(type = "number")]
    pub ended: u64,
    /// What the dealer says about this board (`DEAL-order`).
    #[serde(default)]
    pub advice: AdviceView,
    /// What wants the person now, which the rail shows. A view
    /// written before the rail existed reads with no rows, so a kept tape or a
    /// recorded view never has to be thrown away for a field the core added.
    #[serde(default)]
    pub attention: AttentionView,
}

/// What kind of thing wants the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum AttentionKind {
    /// A run on the card failed, and the work is where it was.
    Failed,
    /// The character stopped on a question, and needs an answer.
    Question,
    /// The character proposed an action and waits for a yes or a no.
    YesToAction,
    /// The work is reported done, and the person's yes checks it.
    YesToWork,
    /// The doer offered other terms.
    YesToTerms,
    /// The person does the work.
    DoTheWork,
    /// The card waits in a way the person should hear about.
    Wait,
    /// No doer can take the card, or its gate ended red.
    Blocked,
    /// The card has waited longer than the repository's patience.
    Stuck,
}

/// One thing that wants the person: which card asked, what it asks, and what
/// answering it frees.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AttentionRow {
    /// What kind of thing it is.
    pub kind: AttentionKind,
    /// The card it belongs to.
    #[ts(type = "number")]
    pub card: u64,
    /// The rule id that put the card in the set, one of the `ATTN-*` ids.
    #[serde(default)]
    pub rule: String,
    /// The work, so the rail names the card without fetching it.
    pub what: String,
    /// The question's id, which [`Intent::Decide`] names; none for any other
    /// kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ask: Option<String>,
    /// The tool the character called, when it asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tool: Option<String>,
    /// What the character would do, whole, when it asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub summary: Option<String>,
    /// How many unfinished cards wait on this card's result, directly or
    /// through a larger card (`TASK-waiting`).
    #[ts(type = "number")]
    pub unblocks: u64,
    /// The card this row groups under: the largest card over it, or the row's
    /// own card when it belongs to no larger one.
    #[ts(type = "number")]
    pub group: u64,
}

/// What wants the person now, the thing to deal with first first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AttentionView {
    /// The rows, [`Limits::attention_rows`] at most.
    pub rows: Vec<AttentionRow>,
    /// How many cards a character works on now, so a quiet rail can say what
    /// the work is doing while it wants nothing.
    #[ts(type = "number")]
    pub working: u64,
    /// How many rows the view leaves out.
    #[ts(type = "number")]
    pub more: u64,
}

/// Where a card stands, in one word, for the status screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// The person is still shaping it.
    Draft,
    /// It needs the person: an answer, a yes, or their own work.
    NeedsYou,
    /// It has no doer, so nobody will do it until someone takes it.
    NoDoer,
    /// A character is at work on it.
    Working,
    /// It is the character's and starts when a character is free.
    Queued,
    /// It is the character's, but no character can start: no model, or the model
    /// host is down.
    Stalled,
    /// It waits on other cards, or on someone else.
    Waiting,
    /// The character's run failed, and the card went back.
    Failed,
    /// It ended with its work accepted.
    Finished,
    /// It ended without its work: declined, given back, or lapsed.
    Stopped,
    /// The person took it back.
    Withdrawn,
}

/// One card on the status screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StatusRow {
    /// The card's number.
    #[ts(type = "number")]
    pub number: u64,
    /// The work.
    pub what: String,
    /// Where it stands.
    pub status: Status,
    /// Who does it.
    pub doer: Who,
    /// The wait the card is in, when it is waiting (`ASG-wait`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wait: Option<WaitView>,
    /// The gate's last result for the card's place, when it has one
    /// (`GATE-run`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub gate: Option<GateView>,
    /// The merge that landed the card's sha, when one has
    /// (`MERGE-once`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub merge: Option<MergeView>,
}

/// Which of the three cases a wait is, for a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum WaitName {
    /// A run, a build, or a script the dispatcher polls.
    Work,
    /// A person: a reviewer, the owner, or someone outside.
    Person,
    /// The world, with a deadline only.
    World,
}

/// One wait as the status screen shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WaitView {
    /// Which of the three cases it is.
    pub on: WaitName,
    /// Who or what it waits on, so the screen says what.
    pub what: String,
    /// When the wait began, RFC 3339 in UTC.
    pub since: String,
    /// When the wait is due, RFC 3339 in UTC, when it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub deadline: Option<String>,
}

/// Every card: the ones still open first, what needs the person first, then
/// the ended ones, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StatusView {
    /// The cards shown, [`Limits::rows`] at most.
    pub cards: Vec<StatusRow>,
    /// How many cards the screen leaves out.
    #[ts(type = "number")]
    pub more: u64,
    /// What went wrong since the core started, newest first,
    /// [`Limits::faults`] at most.
    pub faults: Vec<Fault>,
    /// What the models cost: for each key, and for each character.
    pub spend: SpendView,
    /// What wants the person now, which the rail shows.
    #[serde(default)]
    pub attention: AttentionView,
}

/// What some model requests cost. The cost is a
/// lower bound when any request's cost is unknown, and part of it is a list
/// price when `estimated_micro_usd` is above 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CostView {
    /// The requests.
    #[ts(type = "number")]
    pub requests: u64,
    /// What they cost, in millionths of a US dollar.
    #[ts(type = "number")]
    pub micro_usd: u64,
    /// The part of `micro_usd` that is a list price, not a bill.
    #[ts(type = "number")]
    pub estimated_micro_usd: u64,
    /// The requests whose cost nobody knows.
    #[ts(type = "number")]
    pub unpriced: u64,
    /// The input tokens the requests sent.
    #[ts(type = "number")]
    pub input_tokens: u64,
    /// The output tokens their answers used.
    #[ts(type = "number")]
    pub output_tokens: u64,
}

/// The spend of one key: the provider its requests went through, by the
/// UTC day, week from Monday, and month.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KeySpend {
    /// The provider, as the model's name begins.
    pub key: String,
    /// Since midnight, UTC.
    pub today: CostView,
    /// Since Monday's midnight, UTC.
    pub week: CostView,
    /// Since the first of the month, UTC.
    pub month: CostView,
}

/// The spend of one character this month, UTC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CharacterSpend {
    /// The character's name.
    pub name: String,
    /// Since the first of the month, UTC.
    pub month: CostView,
}

/// What the models cost, for the status screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SpendView {
    /// Each key that spent anything this month, by name.
    pub keys: Vec<KeySpend>,
    /// Each character that spent anything this month, by name.
    pub characters: Vec<CharacterSpend>,
}

/// The part of thread-flow a fault came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    /// The store of entries.
    Store,
    /// A card's session file.
    Session,
    /// The audit file.
    Audit,
    /// A card's files and its scratch area.
    Source,
    /// The model host: the program that runs the model.
    Host,
    /// A run: the character at work on one card.
    Run,
}

/// Something that went wrong, as the person is told it. The core discards no
/// failure: each one becomes a fault, on its card when it has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Fault {
    /// When, RFC 3339, UTC, to the second.
    pub at: String,
    /// Where it went wrong.
    pub part: Part,
    /// The card it happened on, when it happened on one.
    #[ts(type = "number | null")]
    pub card: Option<u64>,
    /// What went wrong, cut to [`Limits::text_bytes`].
    pub text: String,
}

/// A card named beside another: one it waits on, or one that waits on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CardLink {
    /// The card's number.
    #[ts(type = "number")]
    pub number: u64,
    /// The work.
    pub what: String,
    /// Its state.
    pub state: StateName,
}

/// Who wrote a line of a session's log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum LineWriter {
    /// The person, or the core speaking for the person.
    Person,
    /// The character.
    Character,
    /// A tool the character called.
    Tool,
    /// The core: its words to the character, and its check on an action.
    Check,
    /// The core, saying what went wrong.
    Fault,
    /// A model's explanation of the card, kept with the time it gave it.
    Explanation,
}

/// One line of a session's log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LogLine {
    /// Who wrote it.
    pub writer: LineWriter,
    /// What it says, cut to [`Limits::text_bytes`].
    pub text: String,
}

/// The kinds of action the permissions name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ActionKind {
    /// Calling the AI.
    CallAi,
    /// Sending to other people.
    Send,
    /// Writing the person's own entries.
    WriteEntry,
    /// Changing a definition.
    ChangeDefinition,
    /// Erasing.
    Erase,
    /// Reading a source the person has not shown it.
    ReadSource,
    /// Opening or changing a file in the working folder.
    ChangeFile,
    /// Publishing a card's branch, which a run does once, at its end.
    Publish,
    /// Merging a card's branch into the folder's default branch. No
    /// character has this row by default (`MERGE-once`).
    Merge,
    /// Setting something to happen later.
    Schedule,
    /// Touching an account, or money.
    AccountOrMoney,
}

/// Where a script runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ScriptKindName {
    /// In the card's scratch area, with no network.
    Local,
    /// On the build system.
    Build,
}

/// One of a card's scripts (`TASK-scripts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ScriptView {
    /// Its name.
    pub name: String,
    /// Where it runs.
    pub kind: ScriptKindName,
    /// The program, then its arguments, run with no shell.
    pub words: Vec<String>,
}

/// An action the character proposed, waiting for the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Proposal {
    /// The question's id, which [`Intent::Decide`] names.
    pub ask: String,
    /// The kind of action.
    pub action: ActionKind,
    /// The tool the character called.
    pub tool: String,
    /// What it would do, whole: a call too long to show whole is never
    /// proposed.
    pub summary: String,
}

/// How the person reports on a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Reporting {
    /// The card is not the person's to report on now.
    None,
    /// The person does the task and may report it done with a result.
    Result,
}

/// How a folder's gate ended for a card's head (`GATE-run`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum GateOutcome {
    /// The gate passed.
    Green,
    /// The gate failed, or could not run.
    Red,
}

/// The gate's last result for a card's place (`GATE-run`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GateView {
    /// The folder whose gate ran.
    pub folder: String,
    /// The head sha the gate ran on.
    pub sha: String,
    /// How it ended.
    pub outcome: GateOutcome,
    /// The end of its output, bounded by the core.
    pub log_tail: String,
}

/// The most bytes of a card's change its view holds.
pub const DIFF_BYTES: usize = 50_000;

/// What a card's branch changes in its folder, as git's plain text
/// (`RUN-change-shown`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeView {
    /// The text, [`DIFF_BYTES`] at most. The screens show it as it is.
    pub text: String,
    /// Whether the change goes on past the text.
    pub more: bool,
}

/// The most fields of a record a card's view holds; the rest are counted.
pub const WEAVE_FIELDS: usize = 50;

/// One field of a record at rest, as text: its name, and its value in words
/// (`WEAVE-shown-as-text`). A value that is text is that text; any other
/// value is its JSON. The screens show both as text and follow neither.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WeaveFieldView {
    /// The field's name, [`NAME_BYTES`] at most.
    pub name: String,
    /// The field's value as text, [`Limits::text_bytes`] at most.
    pub text: String,
}

/// The record a card was sent to a weave as: the two ids the service keeps,
/// and what the running weave last answered of it. Of that, persistence
/// holds only the reading of a record at rest (`WEAVE-send`,
/// `WEAVE-record-outside`, `WEAVE-record-kept`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WeaveRecordView {
    /// The weave's id.
    pub weave: String,
    /// The id the running weave holds the record under.
    pub record: String,
    /// The name of the state the running weave last answered the record in,
    /// shown as text (`WEAVE-ask-moving`, `WEAVE-shown-as-text`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub state: Option<String>,
    /// What the weave says that state is for, shown as text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub why: Option<String>,
    /// Why the last read of the record failed, until a read answers
    /// (`WEAVE-ask-trouble`); or, while the card asks, why the patch that
    /// carried the person's answer failed (`WEAVE-answer-failed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trouble: Option<String>,
    /// Whether the record came back and the card waits on the person's
    /// answer (`WEAVE-rest-returned`). The state's `why` and the fields are
    /// then the reasons.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asks: bool,
    /// Whether the running weave last answered the record at rest. A
    /// record at rest never accepts the card (`WEAVE-rest-not-done`). At
    /// rest with no kind of rest, the state says no `rests`, and the view
    /// shows the state's name and the fields as they are
    /// (`WEAVE-rest-none`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rested: bool,
    /// The kind of rest of the state the record rests in, when the weave
    /// says one: `finished` shows the fields as the result
    /// (`WEAVE-rest-finished`), `failed` what went wrong
    /// (`WEAVE-rest-failed`), and `forwarded` says that the weave forwarded
    /// the record, which Thread Flow posts nowhere by itself
    /// (`WEAVE-rest-forwarded`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rest: Option<RestName>,
    /// The person's answer, kept while the patch that carries it has
    /// failed, with the reason under `trouble` (`WEAVE-answer-failed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub answer: Option<String>,
    /// The fields of the record as it came to rest, as text,
    /// [`WEAVE_FIELDS`] at most (`WEAVE-shown-as-text`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<WeaveFieldView>,
    /// How many more fields the record holds than the view shows.
    #[serde(default)]
    #[ts(type = "number")]
    pub fields_more: u64,
    /// Whether the card's one wait is on this record now (`WEAVE-wait`), so
    /// the screen says that the card waits on the weave and not on a reply
    /// from outside (`WEAVE-ask-moving`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
}

/// One weave a card can be sent to: the id the `SendToWeave` intent names,
/// and the name a person reads (`WEAVE-send-intent`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WeaveChoice {
    /// The weave's id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
}

/// The weave a card goes through before its doer starts, and where the card
/// stands on that way (`WEAVE-first-view`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FirstView {
    /// The weave's id.
    pub weave: String,
    /// The name a person reads.
    pub name: String,
    /// Where the card stands.
    pub stands: FirstStands,
}

/// Where a card that goes through a weave first stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum FirstStands {
    /// It has not been sent yet.
    Ahead,
    /// Its record is in the weave.
    There,
    /// The weave did not take it, or did not finish it: the doer does not
    /// start until the person sends the card again.
    Stopped,
    /// The record finished, and the doer has its task.
    Through,
}

/// The last outside fact a card saw, and whether the core applied it
/// (`OUT-once`, `OUT-stale`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OutsideView {
    /// The fact's id at its source.
    pub id: String,
    /// The same id under the name the seam uses.
    pub external_id: String,
    /// The folder the fact is about.
    pub folder: String,
    /// The kind's stable word.
    pub kind: String,
    /// The sha the fact names, empty when it names none.
    pub sha: String,
    /// Whether the fact changed the card.
    pub applied: bool,
    /// Why the fact was ignored, when the core ignored it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// The end of a failed gate's output, bounded by `GATE_LOG_BYTES`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub log_tail: Option<String>,
    /// The person a review named, when the fact names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub who: Option<String>,
}

/// The one merge that landed a card's sha (`MERGE-once`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MergeView {
    /// The folder the merge landed in.
    pub folder: String,
    /// The branch it landed on.
    pub branch: String,
    /// The sha that landed.
    pub sha: String,
}

/// One card, opened: everything the task holds, its session, and what the
/// person may do now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CardView {
    /// The card's number.
    #[ts(type = "number")]
    pub number: u64,
    /// The work.
    pub what: String,
    /// Its state.
    pub state: StateName,
    /// Who does it.
    pub doer: Who,
    /// Who asked for it.
    pub requester: Who,
    /// The result, once reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub result: Option<String>,
    /// The terms the doer offered, while a counter stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub offer: Option<String>,
    /// When the task was added, RFC 3339, UTC, to the second.
    pub added: String,
    /// The larger tasks it belongs to, nearest first.
    pub lineage: Vec<String>,
    /// The cards whose results it needs.
    pub waits_on: Vec<CardLink>,
    /// The cards that need its result.
    pub waited_by: Vec<CardLink>,
    /// What it needs from the person, when it needs anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub owed: Option<Owed>,
    /// Whether its work can start.
    pub ready: Readiness,
    /// The moves the person may make now, in the order to show them.
    pub actions: Vec<Action>,
    /// How the person reports on it now.
    pub reporting: Reporting,
    /// What the character is doing on it.
    pub run: RunState,
    /// The actions waiting for the person's yes or no.
    pub proposals: Vec<Proposal>,
    /// The scripts its work may run.
    pub scripts: Vec<ScriptView>,
    /// The end of the session's log, [`Limits::log_lines`] at most.
    pub log: Vec<LogLine>,
    /// How many earlier lines the log leaves out.
    #[ts(type = "number")]
    pub log_more: u64,
    /// Whether a model is explaining the card now.
    pub explaining: bool,
    /// Every entry about the card, oldest first: the newest
    /// [`Limits::log_lines`] at most.
    pub history: Vec<HistoryLine>,
    /// How many earlier entries the history leaves out.
    #[ts(type = "number")]
    pub history_more: u64,
    /// What the card holds beyond its title: the intent, what done looks
    /// like, and what the doer gets. Empty until set.
    pub brief: String,
    /// What it asks of its doer, in order.
    pub needs: Vec<String>,
    /// The branch the card's work is pushed to, when the card has a place
    /// (`RUN-branch`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub branch: Option<String>,
    /// The head sha of the card's place, when it has one (`RUN-branch`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub head: Option<String>,
    /// The gate's last result for the card's place, when it has one
    /// (`GATE-run`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub gate: Option<GateView>,
    /// What the card's branch changes in its folder, when it changes anything
    /// that has not landed (`RUN-change-shown`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub change: Option<ChangeView>,
    /// The merge that landed the card's sha, when one has
    /// (`MERGE-once`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub merge: Option<MergeView>,
    /// The one wait the card is in, when it waits (`ASG-wait`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wait: Option<WaitView>,
    /// The last outside fact the card saw (`OUT-view`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_event: Option<OutsideView>,
    /// The same fact under the shorter name a reader may use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub event: Option<OutsideView>,
    /// The record the card was sent to a weave as, when it was
    /// (`WEAVE-send`). A view written before a card could be sent reads with
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub weave: Option<WeaveRecordView>,
    /// The weave the card goes through before its doer starts, when the card
    /// maker set one (`WEAVE-first-view`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub first: Option<FirstView>,
    /// The weaves the person has added, each one a weave the card can be
    /// sent to (`WEAVE-send-intent`). A view written before a card could be
    /// sent from its screen reads with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weaves: Vec<WeaveChoice>,
    /// The pointer the card carries for what its author said about it, when
    /// it carries one (`TASK-evidence`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub evidence: Option<String>,
    /// The card maker's side of a card in draft; none for any other card.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub draft: Option<DraftView>,
    /// What the card cost with the cards part of it; none before its first
    /// model request.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cost: Option<CostView>,
    /// What wants the person now, which the rail shows.
    #[serde(default)]
    pub attention: AttentionView,
    /// The parts this card broke into, when it holds a fan-out; empty for a
    /// card that does its own work. A view written before a card could hold
    /// parts reads with none.
    #[serde(default)]
    pub parts: Vec<CardLink>,
    /// The question its character stopped on, until the person answers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asked: Option<String>,
    /// The words the model request running on it has written so far, until
    /// the whole answer comes (`RUN-partial`). A view written before a
    /// request's words were shown reads with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub partial: Option<String>,
    /// Whether the card waits for a reply from outside, as an email it sent
    /// and no answer has come for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
}

/// A draft as the card maker and the person are shaping it. The
/// conversation shows through the card's log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DraftView {
    /// The card maker's open question, until the person answers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asking: Option<String>,
    /// Whether the card maker is running now.
    pub thinking: bool,
    /// Who could do it, worked out afresh from the card's needs each time
    /// the view is built.
    pub suggestion: DoerSuggestion,
    /// The doer the person picked in place of the suggestion.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub picked: Option<Who>,
    /// Whether the card maker said it has enough to go on.
    pub ready: bool,
    /// The pointer the draft carries for what its author said about it, when
    /// it carries one (`TASK-evidence`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub evidence: Option<String>,
    /// The parts the card maker suggests the card breaks into, in the order
    /// to start them. Empty when it suggests no breakdown.
    pub parts: Vec<PartDraft>,
}

/// The doer put first for a draft, with why, and the others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DoerSuggestion {
    /// The doer suggested; nobody when no doer meets every need.
    pub doer: Who,
    /// One sentence of why.
    pub reason: String,
    /// The others who meet every need, best first.
    pub others: Vec<Who>,
    /// The doers that do not, each with the first need it missed.
    pub filtered: Vec<FilteredDoer>,
}

/// A doer left out of a suggestion, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilteredDoer {
    /// The doer.
    pub doer: Who,
    /// The need it missed.
    pub missed: String,
}

/// One entry about a card, as a line of its history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HistoryLine {
    /// When it was written, RFC 3339, UTC, to the second.
    pub at: String,
    /// Who wrote it.
    pub who: Who,
    /// What happened.
    pub event: HistoryKind,
    /// Whether it is a doer event: the doer declined, released, was
    /// replaced, dropped, or lapsed. The screens show these strongly.
    pub doer_event: bool,
}

/// What an entry did to a card, with the few details a person needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum HistoryKind {
    /// It began as a draft.
    Drafted,
    /// It was added.
    Added,
    /// The requester asked for the work they drafted.
    Asked,
    /// The doer promised it.
    Promised,
    /// The doer declined it.
    Declined,
    /// The doer offered other terms.
    Countered {
        /// The terms offered.
        offer: String,
    },
    /// The requester took the doer's terms.
    AcceptedTerms,
    /// The requester took the request back.
    Withdrawn,
    /// The doer gave up a promise.
    Released,
    /// The doer said the work is done.
    ReportedDone {
        /// The result.
        result: String,
    },
    /// The requester accepted the work.
    Accepted,
    /// The requester found the work not done.
    Rejected,
    /// A timer ran out.
    Lapsed,
    /// It went to another doer.
    HandedOver {
        /// The new doer.
        doer: Who,
    },
    /// Its doer left it.
    Dropped,
    /// A draft's title changed.
    Retitled,
    /// Its brief changed.
    Brief,
    /// Its needs changed.
    Needs,
    /// The scripts its work may run changed.
    Scripts,
    /// The person's own priority changed.
    Priority {
        /// The priority, or none when it was cleared.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        priority: Option<i64>,
    },
    /// It was sorted.
    Sorted,
    /// Model time was spent on it.
    Spent {
        /// The time, in milliseconds.
        #[ts(type = "number")]
        ms: u64,
    },
    /// An edge was added from or to it.
    Linked {
        /// The other card.
        #[ts(type = "number")]
        other: u64,
        /// Whether this card uses the other's result; when not, one is a
        /// part of the other.
        uses: bool,
    },
}

/// The form that starts a new card: what the person may choose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NewView {
    /// The largest text, in bytes.
    #[ts(type = "number")]
    pub text_bytes: u64,
    /// The cards a new card may wait on: every card that has not ended.
    pub candidates: Vec<CardLink>,
    /// The most cards it may wait on.
    #[ts(type = "number")]
    pub waits_on_most: u64,
    /// What the character would do with a card now, so the form can say when no
    /// model is set.
    pub character: RunState,
    /// What wants the person now, which the rail shows.
    #[serde(default)]
    pub attention: AttentionView,
}

/// The help: the facts the help's text names, so the text never goes stale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HelpView {
    /// The program's version.
    pub version: String,
    /// The largest text, in bytes.
    #[ts(type = "number")]
    pub text_bytes: u64,
    /// How many characters work at once.
    #[ts(type = "number")]
    pub characters_most: u64,
    /// What each kind of action is set to.
    pub permissions: Vec<PermissionRow>,
    /// The model the characters use, in a word, or nothing when none is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
}

/// What the permissions say for one kind of action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    /// It happens at once, with no question.
    Alone,
    /// The character proposes it and waits for the person.
    Propose,
    /// It never happens.
    Never,
}

/// One row of the permissions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PermissionRow {
    /// The kind of action.
    pub action: ActionKind,
    /// What the permissions say for it.
    pub permission: Permission,
}

/// What can go wrong, as one named set (the spec's `protocol-one-error-shape`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    /// The intent is not one the protocol knows, or a field is missing.
    BadIntent,
    /// A text is empty or longer than the limit.
    BadText,
    /// The intent names a card that does not exist.
    NoSuchCard,
    /// The card does not allow that move now.
    Refused,
    /// The store could not be read or written.
    BrokenStore,
    /// The question is no longer waiting.
    NoSuchAsk,
    /// No model is set, so nothing can be explained.
    NoModel,
    /// The card names a character the cast does not hold, or holds disabled.
    NoCharacter,
    /// A model's explanation did not come.
    ExplainFailed,
    /// The card maker's run failed.
    DraftFailed,
    /// The card maker used every request it may make and left neither a
    /// question nor a draft.
    DraftUnfinished,
    /// A settings change was refused.
    SettingsFailed,
    /// A mailbox could not be read.
    MailFailed,
    /// The intent names a weave the person has not added.
    NoSuchWeave,
}

/// A failure, sent as a normal view in the one error shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Failed {
    /// Which failure.
    pub error: ErrorKind,
    /// What it was about, for a log; the screens show their own words for
    /// `error`.
    pub text: String,
}

/// One thread in the Inbox.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxRow {
    /// The mailbox's id.
    pub account: String,
    /// The thread's external id.
    pub id: String,
    /// The subject.
    pub subject: String,
    /// Everyone in it.
    pub participants: Vec<String>,
    /// When the latest message arrived.
    pub at: String,
    /// How many messages it holds.
    pub messages: usize,
    /// Whether the latest is unread.
    pub unread: bool,
}

/// The Inbox: the connected mailboxes and their threads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InboxView {
    /// The mailboxes.
    pub mailboxes: Vec<MailboxRow>,
    /// Every thread, latest first.
    pub threads: Vec<InboxRow>,
    /// What wants the person now, which the rail shows.
    pub attention: AttentionView,
}

/// One message in an opened thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThreadMessageView {
    /// Its external id.
    pub id: String,
    /// The sender.
    pub from: String,
    /// The recipients.
    pub to: Vec<String>,
    /// The subject as the message states it.
    pub subject: String,
    /// When it arrived.
    pub at: String,
    /// Its text body.
    pub body: String,
    /// Its attachments, by name.
    pub attachments: Vec<String>,
}

/// One email thread, opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThreadView {
    /// The mailbox's id.
    pub account: String,
    /// The thread's external id.
    pub id: String,
    /// The subject.
    pub subject: String,
    /// Everyone in it.
    pub participants: Vec<String>,
    /// Its messages, oldest first.
    pub messages: Vec<ThreadMessageView>,
}

/// What goes up to the screens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum View {
    /// The list of cards.
    List(ListView),
    /// One card.
    Card(Box<CardView>),
    /// The new-card form.
    New(NewView),
    /// The help.
    Help(HelpView),
    /// Providers, characters, templates, and roles.
    Settings(SettingsView),
    /// Who exists, what each can do, what is running, and why.
    Roster(RosterView),
    /// The connected mailboxes and their threads.
    Inbox(InboxView),
    /// One email thread.
    Thread(Box<ThreadView>),
    /// One weave: its states, and the records in each.
    Weave(Box<WeaveView>),
    /// Every card and where it stands.
    Status(StatusView),
    /// What the dealer says about the board.
    Advice(AdviceView),
    /// Go to another screen: the answer to an intent that moved the person.
    Go {
        /// Where to.
        view: ViewRef,
    },
    /// Something the core holds changed; a screen asks for its view again.
    Changed,
    /// The intent failed.
    Failed(Failed),
}

/// Reads one intent from JSON, checking its shape and its sizes at the door
/// (the spec's `decided-boundary-validation-no-guessing`).
///
/// # Errors
///
/// [`ErrorKind::BadIntent`] when the bytes are too many, are not an intent,
/// or carry too many cards to wait on or too long a key;
/// [`ErrorKind::BadText`] when a text is empty or over the limit.
pub fn parse_intent(bytes: &[u8]) -> Result<Intent, Failed> {
    if bytes.len() > LIMITS.intent_bytes {
        return Err(failed(ErrorKind::BadIntent, "the intent is too large"));
    }
    let intent: Intent = serde_json::from_slice(bytes)
        .map_err(|err| failed(ErrorKind::BadIntent, &err.to_string()))?;
    match &intent {
        Intent::NewCard {
            what,
            waits_on,
            request,
            ..
        } => {
            check_text(what)?;
            if waits_on.len() > LIMITS.waits_on {
                return Err(failed(ErrorKind::BadIntent, "too many cards to wait on"));
            }
            if request.is_empty() || request.len() > LIMITS.request_bytes {
                return Err(failed(ErrorKind::BadIntent, "the request key"));
            }
        }
        Intent::Say { text, request, .. } | Intent::Answer { text, request, .. } => {
            check_text(text)?;
            if text.trim().is_empty() {
                return Err(failed(ErrorKind::BadText, "the text is blank"));
            }
            if request.is_empty() || request.len() > LIMITS.request_bytes {
                return Err(failed(ErrorKind::BadIntent, "the request key"));
            }
        }
        Intent::PickDoer {
            doer: DoerPick::Character { name },
            ..
        } => {
            if name.is_empty() || name.len() > NAME_BYTES {
                return Err(failed(ErrorKind::BadIntent, "the character's name"));
            }
        }
        Intent::FromThread {
            account,
            id,
            request,
        } => {
            if account.is_empty() || id.is_empty() {
                return Err(failed(ErrorKind::BadIntent, "the thread's mailbox or id"));
            }
            if request.is_empty() || request.len() > LIMITS.request_bytes {
                return Err(failed(ErrorKind::BadIntent, "the request key"));
            }
        }
        Intent::Show {
            view: ViewRef::Weave { id },
        } => {
            if id.is_empty() || id.len() > NAME_BYTES {
                return Err(failed(ErrorKind::BadIntent, "the weave's id"));
            }
        }
        Intent::Report { result, .. } => check_text(result)?,
        Intent::SendToWeave { weave, .. } => {
            if weave.is_empty() || weave.len() > NAME_BYTES {
                return Err(failed(ErrorKind::BadIntent, "the weave's id"));
            }
        }
        Intent::Decide { ask, .. } => {
            if ask.is_empty() || ask.len() > LIMITS.request_bytes {
                return Err(failed(ErrorKind::BadIntent, "the question's id"));
            }
        }
        // `TASK-scripts` bounds every part; the core checks them before the
        // entry is written, and the intent's size bounds the whole.
        Intent::Show { .. }
        | Intent::Move { .. }
        | Intent::Stop { .. }
        | Intent::Explain { .. }
        | Intent::Advise
        | Intent::PickDoer { .. }
        | Intent::AddDraft { .. }
        | Intent::Later { .. }
        | Intent::Retry { .. }
        | Intent::SetScripts { .. }
        | Intent::Settings { .. } => {}
    }
    Ok(intent)
}

/// Checks a text a person wrote against `TASK-terms`: 1 to 1,000 bytes.
///
/// # Errors
///
/// [`ErrorKind::BadText`] when it is empty or too long.
pub fn check_text(text: &str) -> Result<(), Failed> {
    if text.is_empty() {
        Err(failed(ErrorKind::BadText, "the text is empty"))
    } else if text.len() > LIMITS.text_bytes {
        Err(failed(ErrorKind::BadText, "the text is too long"))
    } else {
        Ok(())
    }
}

/// A failure of one kind, about `text`.
#[must_use]
pub fn failed(error: ErrorKind, text: &str) -> Failed {
    Failed {
        error,
        text: cut(text, LIMITS.text_bytes),
    }
}

/// Cuts a text to at most `most` bytes, on a character boundary.
#[must_use]
pub fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}
