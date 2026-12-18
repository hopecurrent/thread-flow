// SPDX-License-Identifier: LicenseRef-Proprietary
// The recorded views, read from test/views/*.json and checked against the
// generated types. A JSON import widens every word to `string`, so the files
// are checked as they load instead: each checker below is typed by the
// generated type it checks, so a variant the core adds fails the typecheck
// here until the checker names it, and a fixture that drifts fails its test.
import { readdirSync, readFileSync } from "node:fs";
import type { Action } from "../../generated/Action.ts";
import type { AdviceRow } from "../../generated/AdviceRow.ts";
import type { AdviceTie } from "../../generated/AdviceTie.ts";
import type { AdviceView } from "../../generated/AdviceView.ts";
import type { AdviceWait } from "../../generated/AdviceWait.ts";
import type { AttentionKind } from "../../generated/AttentionKind.ts";
import type { AttentionRow } from "../../generated/AttentionRow.ts";
import type { AttentionView } from "../../generated/AttentionView.ts";
import type { BlockedCard } from "../../generated/BlockedCard.ts";
import type { ActionKind } from "../../generated/ActionKind.ts";
import type { CardLink } from "../../generated/CardLink.ts";
import type { CardRow } from "../../generated/CardRow.ts";
import type { CardView } from "../../generated/CardView.ts";
import type { CharacterSpend } from "../../generated/CharacterSpend.ts";
import type { CharacterRow } from "../../generated/CharacterRow.ts";
import type { ProviderRow } from "../../generated/ProviderRow.ts";
import type { ProviderTestView } from "../../generated/ProviderTestView.ts";
import type { RoleName } from "../../generated/RoleName.ts";
import type { RoleRow } from "../../generated/RoleRow.ts";
import type { SettingsView } from "../../generated/SettingsView.ts";
import type { InboxRow } from "../../generated/InboxRow.ts";
import type { InboxView } from "../../generated/InboxView.ts";
import type { MailboxKind } from "../../generated/MailboxKind.ts";
import type { MailboxRow } from "../../generated/MailboxRow.ts";
import type { ThreadMessageView } from "../../generated/ThreadMessageView.ts";
import type { ThreadView } from "../../generated/ThreadView.ts";
import type { SourceName } from "../../generated/SourceName.ts";
import type { TemplateRow } from "../../generated/TemplateRow.ts";
import type { RestName } from "../../generated/RestName.ts";
import type { WeaveRecordRow } from "../../generated/WeaveRecordRow.ts";
import type { FolderRow } from "../../generated/FolderRow.ts";
import type { WeaveRow } from "../../generated/WeaveRow.ts";
import type { WeaveRuns } from "../../generated/WeaveRuns.ts";
import type { WeaveStateRow } from "../../generated/WeaveStateRow.ts";
import type { WeaveTestView } from "../../generated/WeaveTestView.ts";
import type { WeaveView } from "../../generated/WeaveView.ts";

import type { CostView } from "../../generated/CostView.ts";
import type { DoerSuggestion } from "../../generated/DoerSuggestion.ts";
import type { DraftView } from "../../generated/DraftView.ts";
import type { Fault } from "../../generated/Fault.ts";
import type { FilteredDoer } from "../../generated/FilteredDoer.ts";
import type { ChangeView } from "../../generated/ChangeView.ts";
import type { FirstStands } from "../../generated/FirstStands.ts";
import type { FirstView } from "../../generated/FirstView.ts";
import type { GateOutcome } from "../../generated/GateOutcome.ts";
import type { GateView } from "../../generated/GateView.ts";
import type { MergeView } from "../../generated/MergeView.ts";
import type { OutsideView } from "../../generated/OutsideView.ts";
import type { HelpView } from "../../generated/HelpView.ts";
import type { HistoryKind } from "../../generated/HistoryKind.ts";
import type { HistoryLine } from "../../generated/HistoryLine.ts";
import type { KeySpend } from "../../generated/KeySpend.ts";
import type { LineWriter } from "../../generated/LineWriter.ts";
import type { ListView } from "../../generated/ListView.ts";
import type { LogLine } from "../../generated/LogLine.ts";
import type { NewView } from "../../generated/NewView.ts";
import type { Owed } from "../../generated/Owed.ts";
import type { Part } from "../../generated/Part.ts";
import type { PartDraft } from "../../generated/PartDraft.ts";
import type { Permission } from "../../generated/Permission.ts";
import type { PermissionRow } from "../../generated/PermissionRow.ts";
import type { Proposal } from "../../generated/Proposal.ts";
import type { ScriptKindName } from "../../generated/ScriptKindName.ts";
import type { ScriptView } from "../../generated/ScriptView.ts";
import type { Status } from "../../generated/Status.ts";
import type { StatusRow } from "../../generated/StatusRow.ts";
import type { SpendView } from "../../generated/SpendView.ts";
import type { StatusView } from "../../generated/StatusView.ts";
import type { WaitName } from "../../generated/WaitName.ts";
import type { WaitView } from "../../generated/WaitView.ts";
import type { Readiness } from "../../generated/Readiness.ts";
import type { RosterCard } from "../../generated/RosterCard.ts";
import type { RosterChoice } from "../../generated/RosterChoice.ts";
import type { RosterDoer } from "../../generated/RosterDoer.ts";
import type { RosterView } from "../../generated/RosterView.ts";
import type { Reporting } from "../../generated/Reporting.ts";
import type { RunState } from "../../generated/RunState.ts";
import type { StateName } from "../../generated/StateName.ts";
import type { WeaveChoice } from "../../generated/WeaveChoice.ts";
import type { WeaveFieldView } from "../../generated/WeaveFieldView.ts";
import type { WeaveRecordView } from "../../generated/WeaveRecordView.ts";
import type { WeaveSettingRow } from "../../generated/WeaveSettingRow.ts";
import type { Who } from "../../generated/Who.ts";
import type { Screen } from "../src/transport.ts";

type Check<T> = (value: unknown, at: string) => T;

function bad(at: string, value: unknown): never {
  throw new Error(`${at}: ${JSON.stringify(value)}`);
}

const text: Check<string> = (value, at) => (typeof value === "string" ? value : bad(at, value));
const bool: Check<boolean> = (value, at) => (typeof value === "boolean" ? value : bad(at, value));
const number: Check<number> = (value, at) =>
  typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : bad(at, value);

const flag: Check<boolean> = (value, at) => (typeof value === "boolean" ? value : bad(at, value));
const integer: Check<number> = (value, at) =>
  typeof value === "number" && Number.isSafeInteger(value) ? value : bad(at, value);

const oneOf =
  <T extends string>(all: Record<T, true>): Check<T> =>
  (value, at) =>
    typeof value === "string" && Object.hasOwn(all, value) ? (value as T) : bad(at, value);

const many =
  <T>(each: Check<T>): Check<T[]> =>
  (value, at) =>
    Array.isArray(value) ? value.map((item, i) => each(item, `${at}[${i}]`)) : bad(at, value);

const maybe =
  <T>(check: Check<T>): Check<T | undefined> =>
  (value, at) =>
    value === undefined ? undefined : check(value, at);

/** An object with exactly these keys; a key checked by `maybe` may be missing. */
function shape<T>(checks: { [K in keyof T]-?: Check<T[K]> }): Check<T> {
  return (value, at) => {
    if (typeof value !== "object" || value === null || Array.isArray(value)) return bad(at, value);
    const given = value as Record<string, unknown>;
    for (const key of Object.keys(given)) {
      if (!Object.hasOwn(checks, key)) bad(`${at}.${key}`, given[key]);
    }
    const out: Record<string, unknown> = {};
    for (const [key, check] of Object.entries<Check<unknown>>(checks)) {
      const checked = check(given[key], `${at}.${key}`);
      if (checked !== undefined) out[key] = checked;
    }
    return out as T;
  };
}

const state = oneOf<StateName>({
  draft: true,
  requested: true,
  countered: true,
  promised: true,
  "reported-done": true,
  accepted: true,
  declined: true,
  withdrawn: true,
  released: true,
  lapsed: true,
});
const owed = oneOf<Owed>({
  answer: true,
  "yes-to-work": true,
  "yes-to-terms": true,
  "yes-to-action": true,
  wait: true,
});
const ready = oneOf<Readiness>({ ready: true, waits: true, ended: true });
const run = oneOf<RunState>({
  idle: true,
  queued: true,
  working: true,
  asks: true,
  "no-model": true,
  "host-down": true,
});
const action = oneOf<Action>({
  promise: true,
  decline: true,
  release: true,
  withdraw: true,
  accept: true,
  reject: true,
});
const actionKind = oneOf<ActionKind>({
  "call-ai": true,
  send: true,
  "write-entry": true,
  "change-definition": true,
  erase: true,
  "read-source": true,
  "change-file": true,
  publish: true,
  merge: true,
  schedule: true,
  "account-or-money": true,
});
const permission = oneOf<Permission>({ alone: true, propose: true, never: true });
const writer = oneOf<LineWriter>({
  person: true,
  character: true,
  tool: true,
  check: true,
  fault: true,
  explanation: true,
});
const reporting = oneOf<Reporting>({ none: true, result: true });

const who: Check<Who> = (value, at) => {
  const kind = (value as { kind?: unknown } | null)?.kind;
  if (kind === "person") return shape<Who>({ kind: oneOf({ person: true }) })(value, at);
  if (kind === "nobody") return shape<Who>({ kind: oneOf({ nobody: true }) })(value, at);
  return shape<Who>({ kind: oneOf({ character: true }), name: text })(value, at);
};

const link = shape<CardLink>({ number, what: text, state });
const row = shape<CardRow>({
  number,
  what: text,
  state,
  doer: who,
  queued_ahead: maybe(number),
  owed: maybe(owed),
  ready,
  waiting: number,
  run,
});
const proposal = shape<Proposal>({ ask: text, action: actionKind, tool: text, summary: text });
const script = shape<ScriptView>({
  name: text,
  kind: oneOf<ScriptKindName>({ local: true, build: true }),
  words: many(text),
});
const line = shape<LogLine>({ writer, text });
type Plain = Exclude<
  HistoryKind["kind"],
  "countered" | "reported-done" | "handed-over" | "priority" | "spent" | "linked"
>;
const plainKind = shape<{ kind: Plain }>({
  kind: oneOf<Plain>({
    drafted: true,
    added: true,
    asked: true,
    promised: true,
    declined: true,
    "accepted-terms": true,
    withdrawn: true,
    released: true,
    accepted: true,
    rejected: true,
    lapsed: true,
    dropped: true,
    retitled: true,
    brief: true,
    needs: true,
    scripts: true,
    sorted: true,
  }),
});
const historyKind: Check<HistoryKind> = (value, at) => {
  const kind = (value as { kind?: unknown } | null)?.kind;
  switch (kind) {
    case "countered":
      return shape<Extract<HistoryKind, { kind: "countered" }>>({
        kind: oneOf({ countered: true }),
        offer: text,
      })(value, at);
    case "reported-done":
      return shape<Extract<HistoryKind, { kind: "reported-done" }>>({
        kind: oneOf({ "reported-done": true }),
        result: text,
      })(value, at);
    case "handed-over":
      return shape<Extract<HistoryKind, { kind: "handed-over" }>>({
        kind: oneOf({ "handed-over": true }),
        doer: who,
      })(value, at);
    case "priority":
      return shape<Extract<HistoryKind, { kind: "priority" }>>({
        kind: oneOf({ priority: true }),
        priority: maybe(integer),
      })(value, at);
    case "spent":
      return shape<Extract<HistoryKind, { kind: "spent" }>>({
        kind: oneOf({ spent: true }),
        ms: number,
      })(value, at);
    case "linked":
      return shape<Extract<HistoryKind, { kind: "linked" }>>({
        kind: oneOf({ linked: true }),
        other: number,
        uses: flag,
      })(value, at);
    case "drafted":
    case "added":
    case "asked":
    case "promised":
    case "declined":
    case "accepted-terms":
    case "withdrawn":
    case "released":
    case "accepted":
    case "rejected":
    case "lapsed":
    case "dropped":
    case "retitled":
    case "brief":
    case "needs":
    case "scripts":
    case "sorted":
      return plainKind(value, at);
    default:
      return bad(at, value);
  }
};
const historyLine = shape<HistoryLine>({
  at: text,
  who,
  event: historyKind,
  doer_event: flag,
});
const permissionRow = shape<PermissionRow>({ action: actionKind, permission });

type Kinded<K extends string, T> = { kind: K } & T;

const attentionKind = oneOf<AttentionKind>({
  failed: true,
  question: true,
  "yes-to-action": true,
  "yes-to-work": true,
  "yes-to-terms": true,
  "do-the-work": true,
  wait: true,
  blocked: true,
  stuck: true,
});
const attentionRow = shape<AttentionRow>({
  kind: attentionKind,
  card: number,
  rule: text,
  what: text,
  ask: maybe(text),
  tool: maybe(text),
  summary: maybe(text),
  unblocks: number,
  group: number,
});
const attentionView = shape<AttentionView>({
  rows: many(attentionRow),
  working: number,
  more: number,
});
const waitName = oneOf<WaitName>({ work: true, person: true, world: true });
const adviceWait = shape<AdviceWait>({
  on: waitName,
  what: text,
  until: maybe(text),
});
const adviceTie = shape<AdviceTie>({ start: number, end: number });
const adviceRow = shape<AdviceRow>({
  order: number,
  card: number,
  what: text,
  action: maybe(action),
  rule: text,
  wait: maybe(adviceWait),
  tie: adviceTie,
});
const adviceView = shape<AdviceView>({
  rows: many(adviceRow),
  sentence: maybe(text),
});

const sourceName = oneOf<SourceName>({ builtin: true, user: true });
const roleName = oneOf<RoleName>({
  "card-maker": true,
  doer: true,
  explainer: true,
  dealer: true,
});
const providerTest = shape<ProviderTestView>({ ok: flag, text, at: text });
const providerRow = shape<ProviderRow>({
  id: text,
  label: text,
  baseUrl: text,
  keyEnv: many(text),
  baseEnv: many(text),
  models: many(text),
  hosted: flag,
  enabled: flag,
  source: sourceName,
  lastTest: maybe(providerTest),
});
const templateRow = shape<TemplateRow>({
  id: text,
  version: number,
  name: text,
  capabilities: many(text),
});
const characterRow = shape<CharacterRow>({
  id: text,
  name: text,
  provider: text,
  model: text,
  prompt: text,
  capabilities: many(text),
  tools: many(text),
  permissions: many(permissionRow),
  enabled: flag,
  template: maybe(text),
  roles: many(roleName),
});
const roleRow = shape<RoleRow>({ role: roleName, character: maybe(text) });
const mailboxKind = oneOf<MailboxKind>({ maildir: true, imap: true });
const mailboxRow = shape<MailboxRow>({
  id: text,
  label: text,
  address: text,
  kind: mailboxKind,
  path: maybe(text),
  host: maybe(text),
  port: maybe(number),
  user: maybe(text),
  keyEnv: maybe(text),
  folder: maybe(text),
  enabled: flag,
});
const weaveTest = shape<WeaveTestView>({ ok: flag, text, at: text });
const weaveRuns = shape<WeaveRuns>({ file: text, port: number });
const weaveSetting: Check<WeaveSettingRow> = (value, at) => {
  const kind = (value as { kind?: unknown } | null)?.kind;
  if (kind === "model_address")
    return shape<WeaveSettingRow>({ kind: oneOf({ model_address: true }), name: text })(value, at);
  if (kind === "model_name")
    return shape<WeaveSettingRow>({ kind: oneOf({ model_name: true }), name: text })(value, at);
  if (kind === "secret")
    return shape<WeaveSettingRow>({ kind: oneOf({ secret: true }), name: text, variable: text })(
      value,
      at,
    );
  return shape<WeaveSettingRow>({ kind: oneOf({ typed: true }), name: text, value: text })(
    value,
    at,
  );
};
const weaveRow = shape<WeaveRow>({
  id: text,
  name: text,
  address: text,
  tokenEnv: maybe(text),
  lastTest: maybe(weaveTest),
  runs: maybe(weaveRuns),
  fault: maybe(text),
  settings: maybe(many(weaveSetting)),
});
const folderRow = shape<FolderRow>({
  id: text,
  name: text,
  path: text,
  branch: text,
  gate: many(text),
  scripts: many(script),
  placeRoot: maybe(text),
});
const settingsView = shape<Kinded<"settings", SettingsView>>({
  kind: oneOf({ settings: true }),
  providers: many(providerRow),
  templates: many(templateRow),
  characters: many(characterRow),
  roles: many(roleRow),
  mailboxes: many(mailboxRow),
  weaves: many(weaveRow),
  folders: many(folderRow),
  attention: attentionView,
});
const inboxRow = shape<InboxRow>({
  account: text,
  id: text,
  subject: text,
  participants: many(text),
  at: text,
  messages: number,
  unread: flag,
});
const inboxView = shape<Kinded<"inbox", InboxView>>({
  kind: oneOf({ inbox: true }),
  mailboxes: many(mailboxRow),
  threads: many(inboxRow),
  attention: attentionView,
});
const threadMessage = shape<ThreadMessageView>({
  id: text,
  from: text,
  to: many(text),
  subject: text,
  at: text,
  body: text,
  attachments: many(text),
});
const threadView = shape<Kinded<"thread", ThreadView>>({
  kind: oneOf({ thread: true }),
  account: text,
  id: text,
  subject: text,
  participants: many(text),
  messages: many(threadMessage),
});

const listView = shape<Kinded<"list", ListView>>({
  kind: oneOf({ list: true }),
  cards: many(row),
  more: number,
  ended: number,
  advice: adviceView,
  attention: attentionView,
});
const doerSuggestion = shape<DoerSuggestion>({
  doer: who,
  reason: text,
  others: many(who),
  filtered: many(shape<FilteredDoer>({ doer: who, missed: text })),
});
const partDraft = shape<PartDraft>({
  what: text,
  brief: text,
  needs: many(text),
  doer: maybe(text),
  claims: many(text),
  waits_on: many(number),
  conflict: many(text),
});
const draftView = shape<DraftView>({
  asking: maybe(text),
  thinking: flag,
  suggestion: doerSuggestion,
  picked: maybe(who),
  ready: flag,
  evidence: maybe(text),
  parts: many(partDraft),
});
const costView = shape<CostView>({
  requests: number,
  micro_usd: number,
  estimated_micro_usd: number,
  unpriced: number,
  input_tokens: number,
  output_tokens: number,
});
const spendView = shape<SpendView>({
  keys: many(shape<KeySpend>({ key: text, today: costView, week: costView, month: costView })),
  characters: many(shape<CharacterSpend>({ name: text, month: costView })),
});
const waitView = shape<WaitView>({
  on: waitName,
  what: text,
  since: text,
  deadline: maybe(text),
});

const gateOutcome = oneOf<GateOutcome>({ green: true, red: true });
const changeView = shape<ChangeView>({ text, more: flag });
const gateView = shape<GateView>({
  folder: text,
  sha: text,
  outcome: gateOutcome,
  log_tail: text,
});
const mergeView = shape<MergeView>({
  folder: text,
  branch: text,
  sha: text,
});
const outsideView = shape<OutsideView>({
  id: text,
  external_id: text,
  folder: text,
  kind: text,
  sha: text,
  applied: bool,
  reason: maybe(text),
  log_tail: maybe(text),
  who: maybe(text),
});
const restOf = oneOf<RestName>({ finished: true, failed: true, returned: true, forwarded: true });
const weaveFieldView = shape<WeaveFieldView>({ name: text, text });
const weaveRecordView = shape<WeaveRecordView>({
  weave: text,
  record: text,
  state: maybe(text),
  why: maybe(text),
  trouble: maybe(text),
  asks: maybe(bool),
  rested: maybe(bool),
  rest: maybe(restOf),
  answer: maybe(text),
  fields: maybe(many(weaveFieldView)),
  fields_more: number,
  waits: maybe(bool),
});
const weaveChoice = shape<WeaveChoice>({ id: text, name: text });
const firstView = shape<FirstView>({
  weave: text,
  name: text,
  stands: oneOf<FirstStands>({ ahead: true, there: true, stopped: true, through: true }),
});

const cardView = shape<Kinded<"card", CardView>>({
  kind: oneOf({ card: true }),
  number,
  what: text,
  state,
  doer: who,
  requester: who,
  result: maybe(text),
  offer: maybe(text),
  added: text,
  lineage: many(text),
  waits_on: many(link),
  waited_by: many(link),
  owed: maybe(owed),
  ready,
  actions: many(action),
  reporting,
  run,
  proposals: many(proposal),
  scripts: many(script),
  log: many(line),
  log_more: number,
  explaining: bool,
  history: many(historyLine),
  history_more: number,
  brief: text,
  needs: many(text),
  branch: maybe(text),
  head: maybe(text),
  change: maybe(changeView),
  gate: maybe(gateView),
  merge: maybe(mergeView),
  wait: maybe(waitView),
  last_event: maybe(outsideView),
  event: maybe(outsideView),
  weave: maybe(weaveRecordView),
  first: maybe(firstView),
  weaves: maybe(many(weaveChoice)),
  evidence: maybe(text),
  draft: maybe(draftView),
  cost: maybe(costView),
  attention: attentionView,
  parts: many(link),
  asked: maybe(text),
  partial: maybe(text),
  waiting: maybe(bool),
});
const newView = shape<Kinded<"new", NewView>>({
  kind: oneOf({ new: true }),
  text_bytes: number,
  candidates: many(link),
  waits_on_most: number,
  character: run,
  attention: attentionView,
});
const helpView = shape<Kinded<"help", HelpView>>({
  kind: oneOf({ help: true }),
  version: text,
  text_bytes: number,
  characters_most: number,
  permissions: many(permissionRow),
  model: maybe(text),
});

const statusRow = shape<StatusRow>({
  number,
  what: text,
  status: oneOf<Status>({
    draft: true,
    "needs-you": true,
    "no-doer": true,
    working: true,
    queued: true,
    stalled: true,
    waiting: true,
    failed: true,
    finished: true,
    stopped: true,
    withdrawn: true,
  }),
  doer: who,
  wait: maybe(waitView),
  gate: maybe(gateView),
  merge: maybe(mergeView),
});
const fault = shape<Fault>({
  at: text,
  part: oneOf<Part>({
    store: true,
    session: true,
    audit: true,
    source: true,
    host: true,
    run: true,
  }),
  card: (value, at) => (value === null ? null : number(value, at)),
  text,
});
const statusView = shape<Kinded<"status", StatusView>>({
  kind: oneOf({ status: true }),
  cards: many(statusRow),
  more: number,
  faults: many(fault),
  spend: spendView,
  attention: attentionView,
});
const rosterDoer = shape<RosterDoer>({
  who,
  capabilities: many(text),
  freeNow: flag,
  cost: text,
  running: many(number),
});
const rest = restOf;
const weaveRecord = shape<WeaveRecordRow>({ id: text, since: text });
const weaveState = shape<WeaveStateRow>({
  name: text,
  why: maybe(text),
  rest: maybe(rest),
  records: many(weaveRecord),
  more: flag,
});
const weaveView = shape<Kinded<"weave", WeaveView>>({
  kind: oneOf({ weave: true }),
  id: text,
  name: text,
  why: maybe(text),
  start: maybe(text),
  states: many(weaveState),
  trouble: maybe(text),
  fault: maybe(text),
});
const rosterCard = shape<RosterCard>({
  number,
  what: text,
  doer: who,
  state: text,
  reason: text,
});
const blockedCard = shape<BlockedCard>({
  number,
  what: text,
  reason: text,
  filtered: many(shape<FilteredDoer>({ doer: who, missed: text })),
});
const rosterChoice = shape<RosterChoice>({ card: number, doer: who, reason: text });
const rosterView = shape<Kinded<"roster", RosterView>>({
  kind: oneOf({ roster: true }),
  doers: many(rosterDoer),
  cards: many(rosterCard),
  blocked: many(blockedCard),
  last: maybe(rosterChoice),
  attention: attentionView,
});

function read<T>(name: string, check: Check<T>): T {
  const file = new URL(`./views/${name}.json`, import.meta.url);
  return check(JSON.parse(readFileSync(file, "utf8")), name);
}

export const listEmpty = read("list-empty", listView);
export const listFull = read("list-full", listView);
export const cardYesToWork = read("card-yes-to-work", cardView);
export const cardPerson = read("card-person", cardView);
export const cardCharacterRunning = read("card-character-running", cardView);
export const cardLinks = read("card-links", cardView);
export const cardParts = read("card-parts", cardView);
export const cardAsked = read("card-asked", cardView);
export const cardFailed = read("card-failed", cardView);
export const cardExplaining = read("card-explaining", cardView);
export const cardDraftAsking = read("card-draft-asking", cardView);
export const cardDraftPlain = read("card-draft-plain", cardView);
export const cardDraftParts = read("card-draft-parts", cardView);
export const cardWaiting = read("card-waiting", cardView);
export const cardRecordReturned = read("card-record-returned", cardView);
export const cardRecordAnswerFailed = read("card-record-answer-failed", cardView);
export const cardRecordFinished = read("card-record-finished", cardView);
export const cardRecordFailed = read("card-record-failed", cardView);
export const cardRecordForwarded = read("card-record-forwarded", cardView);
export const cardRecordNoRest = read("card-record-no-rest", cardView);
export const cardRecordWaiting = read("card-record-waiting", cardView);
export const newModel = read("new-model", newView);
export const newNoModel = read("new-no-model", newView);
export const helpModel = read("help", helpView);
export const helpNoModel = read("help-no-model", helpView);
export const statusEmpty = read("status-empty", statusView);
export const statusAll = read("status-all", statusView);
export const statusFaults = read("status-faults", statusView);
export const rosterFixture = read("roster", rosterView);
export const settingsViewFixture = read("settings", settingsView);
export const inboxViewFixture = read("inbox", inboxView);
export const threadViewFixture = read("thread", threadView);
export const weaveViewFixture = read("weave", weaveView);
export const weaveTroubleFixture = read("weave-trouble", weaveView);
export const weaveFaultFixture = read("weave-fault", weaveView);

/** Every recorded view, by its file's name. */
export const ALL: Readonly<Record<string, Screen>> = {
  "list-empty": listEmpty,
  "list-full": listFull,
  "card-yes-to-work": cardYesToWork,
  "card-person": cardPerson,
  "card-character-running": cardCharacterRunning,
  "card-links": cardLinks,
  "card-parts": cardParts,
  "card-asked": cardAsked,
  "card-failed": cardFailed,
  "card-explaining": cardExplaining,
  "card-draft-asking": cardDraftAsking,
  "card-draft-plain": cardDraftPlain,
  "card-draft-parts": cardDraftParts,
  "card-waiting": cardWaiting,
  "card-record-returned": cardRecordReturned,
  "card-record-answer-failed": cardRecordAnswerFailed,
  "card-record-finished": cardRecordFinished,
  "card-record-failed": cardRecordFailed,
  "card-record-forwarded": cardRecordForwarded,
  "card-record-no-rest": cardRecordNoRest,
  "card-record-waiting": cardRecordWaiting,
  "new-model": newModel,
  "new-no-model": newNoModel,
  help: helpModel,
  "help-no-model": helpNoModel,
  "status-empty": statusEmpty,
  "status-all": statusAll,
  "status-faults": statusFaults,
  roster: rosterFixture,
  settings: settingsViewFixture,
  inbox: inboxViewFixture,
  thread: threadViewFixture,
  weave: weaveViewFixture,
  "weave-trouble": weaveTroubleFixture,
  "weave-fault": weaveFaultFixture,
};

/** The checker for any screen, for the test of the checker itself. */
export function checkScreen(value: unknown): Screen {
  const kind = (value as { kind?: unknown } | null)?.kind;
  if (kind === "list") return listView(value, "list");
  if (kind === "card") return cardView(value, "card");
  if (kind === "new") return newView(value, "new");
  if (kind === "status") return statusView(value, "status");
  if (kind === "roster") return rosterView(value, "roster");
  if (kind === "settings") return settingsView(value, "settings");
  if (kind === "inbox") return inboxView(value, "inbox");
  if (kind === "thread") return threadView(value, "thread");
  if (kind === "weave") return weaveView(value, "weave");
  return helpView(value, "help");
}

/**
 * The views kept from the app's dumps, as regression fixtures: each file in
 * test/views/kept/ by its name, checked as it loads (`cargo xtask keep-dump`).
 */
export const KEPT: Readonly<Record<string, Screen>> = Object.fromEntries(
  readdirSync(new URL("./views/kept/", import.meta.url))
    .filter((file) => file.endsWith(".json"))
    .sort()
    .map((file) => {
      const name = file.slice(0, -".json".length);
      const path = new URL(`./views/kept/${file}`, import.meta.url);
      return [`kept/${name}`, checkScreen(JSON.parse(readFileSync(path, "utf8")))];
    }),
);
