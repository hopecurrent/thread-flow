// SPDX-License-Identifier: LicenseRef-Proprietary
// One card, opened: everything the view holds, and a named control for each
// thing the core says the person may do now. A card in draft shows the
// conversation that is making it, beside the card as it forms.
import type { Action } from "../../../generated/Action.ts";
import type { CardLink } from "../../../generated/CardLink.ts";
import type { CardView } from "../../../generated/CardView.ts";
import type { Decision } from "../../../generated/Decision.ts";
import type { DoerPick } from "../../../generated/DoerPick.ts";
import type { DraftView } from "../../../generated/DraftView.ts";
import type { HistoryLine } from "../../../generated/HistoryLine.ts";
import type { LogLine } from "../../../generated/LogLine.ts";
import type { PartDraft } from "../../../generated/PartDraft.ts";
import type { Proposal } from "../../../generated/Proposal.ts";
import type { Who } from "../../../generated/Who.ts";
import { isBlank, named, type Fields } from "../form.ts";
import { h, type Child, type Handler, type VNode } from "../h.ts";
import { prose } from "../prose.ts";
import { toFragment } from "../route.ts";
import { cost, count, fill, S, when, who } from "../strings.ts";
import type { Send } from "./send.ts";

const fact = (term: string, ...value: Child[]): VNode[] => [
  h("dt", {}, term),
  h("dd", {}, ...value),
];

function facts(view: CardView): VNode {
  const showRun = view.run !== "idle" || view.doer.kind === "character";
  return h(
    "dl",
    { class: "facts" },
    fact(S.card.state, S.state[view.state]),
    fact(S.card.doer, who(view.doer)),
    fact(S.card.requester, who(view.requester)),
    fact(S.card.added, h("time", { datetime: view.added }, when(view.added))),
    view.cost !== undefined && fact(S.card.cost, cost(view.cost)),
    view.lineage.length > 0 &&
      fact(
        S.card.lineage,
        h(
          "ol",
          {},
          view.lineage.map((task) => h("li", {}, task)),
        ),
      ),
    showRun && fact(S.card.character, S.run[view.run]),
    view.branch !== undefined &&
      fact(
        S.card.branch,
        view.head === undefined ? view.branch : `${view.branch} ${S.card.head} ${view.head}`,
      ),
    view.gate !== undefined &&
      fact(S.card.gate, `${S.card.gateOutcome[view.gate.outcome]} ${view.gate.sha}`),
    view.merge !== undefined &&
      fact(S.card.merge, `${view.merge.branch} ${S.card.head} ${view.merge.sha}`),
    view.last_event !== undefined &&
      fact(
        S.card.outsideEvent,
        view.last_event.applied
          ? fill(S.card.eventApplied, { kind: view.last_event.kind, sha: view.last_event.sha })
          : fill(S.card.eventIgnored, {
              kind: view.last_event.kind,
              sha: view.last_event.sha,
              reason: view.last_event.reason ?? "",
            }),
      ),
  );
}

const words = (heading: string, text: string | undefined): Child =>
  text !== undefined && h("section", {}, h("h2", {}, heading), prose(text));

/** What a card holds beyond its title; empty until the card maker sets it. */
const brief = (view: CardView): Child =>
  view.brief !== "" && h("section", {}, h("h2", {}, S.card.brief), prose(view.brief));

/**
 * Who writes Markdown in a log: a model, and the person, who may too. A
 * tool's output and the core's checks are shown as they are.
 */
const writesProse = (line: LogLine): boolean =>
  line.writer === "character" || line.writer === "explanation" || line.writer === "person";

/** What a card asks of its doer, in order. */
const needs = (view: CardView): Child =>
  view.needs.length > 0 &&
  h(
    "section",
    {},
    h("h2", {}, S.card.needs),
    h(
      "ul",
      { class: "needs" },
      view.needs.map((need) => h("li", {}, need)),
    ),
  );

function links(heading: string, prefix: string, cards: readonly CardLink[], note: Child): Child {
  if (cards.length === 0) return null;
  return h(
    "section",
    {},
    h("h2", {}, heading),
    note,
    h(
      "ul",
      { class: "links" },
      cards.map((card) =>
        h(
          "li",
          {},
          h(
            "a",
            {
              id: `${prefix}-${card.number}`,
              href: toFragment({ kind: "card", number: card.number }),
            },
            card.what,
          ),
          h("span", { class: "quiet" }, S.state[card.state]),
        ),
      ),
    ),
  );
}

function moves(view: CardView, send: Send): Child {
  const stops = view.run === "working" || view.run === "asks";
  if (view.actions.length === 0 && !stops) return null;
  const move = (action: Action) =>
    h(
      "button",
      {
        type: "button",
        id: `move-${action}`,
        on: { click: () => send({ kind: "move", card: view.number, action }) },
      },
      S.card.move[action],
    );
  const stop = h(
    "button",
    { type: "button", id: "stop", on: { click: () => send({ kind: "stop", card: view.number }) } },
    S.card.stop,
  );
  return h(
    "section",
    {},
    h("h2", {}, S.card.moves),
    h("p", { class: "buttons" }, view.actions.map(move), stops && stop),
  );
}

function explain(view: CardView, send: Send): Child {
  return h(
    "div",
    {},
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        {
          type: "button",
          id: "explain",
          disabled: view.explaining,
          on: { click: () => send({ kind: "explain", card: view.number }) },
        },
        S.card.explain.button,
      ),
    ),
    view.explaining && h("p", { class: "quiet", role: "status" }, S.card.explain.running),
  );
}

function report(view: CardView, send: Send): Child {
  if (view.reporting !== "result") return null;
  const id = `result-${view.number}`;
  const submit: Handler = (event) => {
    event.preventDefault();
    const [result] = named(event.currentTarget as Fields, "result");
    if (!result) return;
    if (isBlank(result)) result.focus();
    else send({ kind: "report", card: view.number, result: result.value });
  };
  return h(
    "form",
    { id: "report", novalidate: true, on: { submit } },
    h("label", { for: id }, S.card.report.label),
    h("textarea", { id, name: "result", rows: "4", "aria-required": "true" }),
    h(
      "p",
      { class: "buttons" },
      h("button", { type: "submit", id: "report-send" }, S.card.report.send),
    ),
  );
}

function proposals(view: CardView, send: Send): Child {
  if (view.proposals.length === 0) return null;
  const many = view.proposals.length > 1;
  const button = (proposal: Proposal, n: number, decision: Decision): VNode => {
    const label = S.card.decide[decision];
    const { summary } = proposal;
    return h(
      "button",
      {
        type: "button",
        id: `${decision}-${proposal.ask}`,
        "aria-label": many
          ? fill(S.card.decide.nameOf, { label, n, summary })
          : fill(S.card.decide.name, { label, summary }),
        on: {
          click: () => send({ kind: "decide", card: view.number, ask: proposal.ask, decision }),
        },
      },
      label,
    );
  };
  return h(
    "section",
    {},
    h("h2", {}, S.card.asks),
    view.proposals.map((proposal, index) =>
      h(
        "div",
        { class: "proposal" },
        h("p", { class: "words" }, proposal.summary),
        h(
          "p",
          { class: "quiet" },
          fill(S.card.kind, { kind: S.kind[proposal.action], tool: proposal.tool }),
        ),
        h(
          "p",
          { class: "buttons" },
          button(proposal, index + 1, "allow"),
          button(proposal, index + 1, "refuse"),
        ),
      ),
    ),
  );
}

/**
 * The words a model is writing now, drawn as they come until the whole answer
 * takes their place in the log. They are no live region: the status line says
 * once that words are coming, and a screen reader reads them when asked, not
 * each time they grow. With reduced motion they are not drawn until whole
 * (the spec's accessibility-follows-system-settings; `screen.css`).
 */
function writing(text: string): VNode {
  return h("div", { class: "writing" }, prose(text));
}

/** A character's or an explanation's words so far, on a card that is not a draft. */
const inFlight = (view: CardView): Child =>
  view.draft === undefined && view.partial !== undefined && writing(view.partial);

function logSection(view: CardView, heading: string, lines: readonly LogLine[]): Child {
  if (lines.length === 0 && view.log_more === 0) return null;
  return h(
    "section",
    {},
    h("h2", {}, heading),
    view.log_more > 0 && h("p", { class: "quiet" }, count(S.card.logMore, view.log_more)),
    h(
      "ol",
      { class: "log" },
      lines.map((line) =>
        h(
          "li",
          { "data-writer": line.writer },
          h("span", { class: "writer" }, S.card.writer[line.writer]),
          writesProse(line) ? prose(line.text) : h("span", { class: "words" }, line.text),
        ),
      ),
    ),
  );
}

/** A card maker's tool call is in the session, and is not talk. */
const isMakerCall = (line: LogLine): boolean =>
  line.writer === "character" && /^(draft|ask|ready|read|ls|find|grep) \{/.test(line.text);

/** The maker's own card tools, which a card it did not make never calls. */
const isCardMakerCall = (line: LogLine): boolean =>
  line.writer === "character" && /^(draft|ask|ready) \{/.test(line.text);

/** A card the card maker made keeps its making conversation in its history. */
const madeByConversation = (view: CardView): boolean =>
  view.history.some((line) => line.event.kind === "drafted");

/**
 * The talk in a maker's conversation: the person, the maker's own words, an
 * explanation, or a fault. The tool calls, their results and the core's
 * checks stay in the session for the model and the audit.
 */
const isTalk = (line: LogLine): boolean =>
  (line.writer === "person" ||
    line.writer === "character" ||
    line.writer === "explanation" ||
    line.writer === "fault") &&
  !isMakerCall(line);

const log = (view: CardView): Child =>
  logSection(
    view,
    S.card.log,
    view.log.filter(madeByConversation(view) ? isTalk : (line) => !isCardMakerCall(line)),
  );

/**
 * The conversation without the open question, which the answer line asks in
 * its own label: each fact once on the screen.
 */
function conversationLines(view: CardView, draft: DraftView): readonly LogLine[] {
  const lines = view.log.filter(isTalk);
  if (draft.asking === undefined) return lines;
  for (let at = lines.length - 1; at >= 0; at -= 1) {
    const line = lines[at];
    if (line?.writer === "character" && line.text === draft.asking) {
      lines.splice(at, 1);
      break;
    }
  }
  return lines;
}

/** What an entry did, in the catalog's words. */
function happened(line: HistoryLine): string {
  const { event } = line;
  const words = S.card.event;
  switch (event.kind) {
    case "countered":
      return fill(words.countered, { offer: event.offer });
    case "reported-done":
      return fill(words["reported-done"], { result: event.result });
    case "handed-over":
      return fill(words["handed-over"], { doer: who(event.doer) });
    case "priority":
      return event.priority === undefined
        ? words.priorityCleared
        : fill(words.priority, { priority: event.priority });
    case "spent":
      return fill(words.spent, { ms: event.ms });
    case "linked":
      return fill(event.uses ? words.linkedUses : words.linkedPart, { other: event.other });
    default:
      return words[event.kind];
  }
}

function past(view: CardView): Child {
  if (view.history.length === 0 && view.history_more === 0) return null;
  return h(
    "section",
    { class: "history-section" },
    h("h2", {}, S.card.history),
    view.history_more > 0 &&
      h("p", { class: "quiet" }, count(S.card.historyMore, view.history_more)),
    h(
      "ol",
      { class: "history" },
      view.history.map((line) =>
        h(
          "li",
          line.doer_event ? { class: "doer-event", "data-doer-event": true } : {},
          h("time", { datetime: line.at }, when(line.at)),
          h("span", { class: "writer" }, who(line.who)),
          h("span", { class: "words" }, happened(line)),
          line.doer_event && h("strong", { class: "doer-mark" }, S.card.doerEvent),
        ),
      ),
    ),
  );
}

const pick = (doer: Who): DoerPick => {
  if (doer.kind === "person") return { kind: "person" };
  if (doer.kind === "character") return { kind: "character", name: doer.name };
  return { kind: "nobody" };
};

const same = (a: Who, b: Who): boolean => {
  if (a.kind === "character" && b.kind === "character") return a.name === b.name;
  return a.kind === b.kind;
};

const doerName = (doer: Who): string => (doer.kind === "nobody" ? S.draft.nobody : who(doer));

/** Every doer who can, and no doer yet, as a button that picks it. */
function doers(view: CardView, draft: DraftView, send: Send): VNode {
  const suggested = draft.suggestion.doer;
  const can: Who[] = [
    ...(suggested.kind === "nobody" ? [] : [suggested]),
    ...draft.suggestion.others,
  ];
  const active = draft.picked ?? suggested;
  const button = (doer: Who, at: number): VNode =>
    h(
      "button",
      {
        type: "button",
        id: `doer-${at}`,
        class: "doer",
        "aria-pressed": same(doer, active) ? "true" : "false",
        on: { click: () => send({ kind: "pick-doer", card: view.number, doer: pick(doer) }) },
      },
      doerName(doer),
    );
  return h(
    "section",
    {},
    h("h2", {}, S.draft.doers),
    h(
      "p",
      { class: "buttons" },
      can.map((doer, at) => button(doer, at)),
      button({ kind: "nobody" }, can.length),
    ),
    reason(draft),
  );
}

/** Which way the draft goes once it is added: first through a weave and then
 *  to its doer, or straight to its doer (`WEAVE-first-view`). It says nothing
 *  while there is no weave to choose. */
function way(view: CardView, draft: DraftView): Child {
  const words = S.draft.way;
  const doer = draft.picked ?? draft.suggestion.doer;
  const then = doer.kind === "nobody" ? words.anybody : who(doer);
  if (view.first !== undefined) {
    return h("p", { class: "way" }, fill(words.first, { weave: view.first.name, doer: then }));
  }
  if ((view.weaves ?? []).length === 0) return null;
  return h("p", { class: "way" }, fill(words.straight, { doer: then }));
}

/** Why the first doer comes first, or why no doer meets every need. */
function reason(draft: DraftView): Child {
  const { doer, reason: why } = draft.suggestion;
  if (doer.kind === "nobody") return why !== "" && h("p", { class: "quiet" }, why);
  return h("p", { class: "quiet" }, fill(S.draft.suggested, { who: who(doer), reason: why }));
}

/** The line that answers the open question, or says more. */
function answer(view: CardView, draft: DraftView, send: Send, request: string): VNode {
  const form = `say-${view.number}`;
  const line = `say-text-${view.number}`;
  const submit: Handler = (event) => {
    event.preventDefault();
    if (draft.thinking) return;
    const fields = event.currentTarget as Fields;
    const [text] = named(fields, "text");
    if (!text) return;
    if (isBlank(text)) {
      text.focus();
      return;
    }
    const key = fields.dataset?.request ?? request;
    send({ kind: "say", card: view.number, text: text.value, request: key });
    text.value = "";
    // A second answer says something new, so it takes a key of its own.
    if (fields.dataset) fields.dataset.request = crypto.randomUUID();
  };
  return h(
    "form",
    { id: form, novalidate: true, "data-request": request, on: { submit } },
    h("label", { for: line }, draft.asking ?? S.draft.say),
    h("input", { id: line, name: "text", type: "text", "aria-required": "true" }),
    draft.thinking &&
      h(
        "p",
        { class: "quiet", role: "status" },
        view.partial === undefined ? S.draft.thinking : S.draft.writing,
      ),
    draft.thinking && view.partial !== undefined && writing(view.partial),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        {
          type: "submit",
          id: `say-send-${view.number}`,
          disabled: draft.thinking,
        },
        S.draft.send,
      ),
    ),
  );
}

function draftMoves(view: CardView, draft: DraftView, send: Send): VNode {
  const add = h(
    "button",
    {
      type: "button",
      id: "add-draft",
      on: { click: () => send({ kind: "add-draft", card: view.number }) },
    },
    S.draft.add,
  );
  const startOver = h(
    "button",
    {
      type: "button",
      id: "start-over",
      on: { click: () => send({ kind: "move", card: view.number, action: "withdraw" }) },
    },
    S.draft.startOver,
  );
  return h(
    "section",
    {},
    draft.ready && h("p", { class: "quiet" }, S.draft.ready),
    h("p", { class: "buttons" }, add, startOver),
  );
}

/** One part of the fan-out the card maker suggests, as a row the person
 *  reads: its work, its doer, what it touches, what it waits on, and the
 *  paths another part touches too. */
function partRow(index: number, part: PartDraft): VNode {
  const facts = [
    part.doer !== undefined && fill(S.draft.partDoer, { who: part.doer }),
    part.claims.length > 0 && fill(S.draft.partClaim, { paths: part.claims.join(", ") }),
    part.waits_on.length > 0 &&
      fill(S.draft.partWaits, {
        parts: part.waits_on.map((at) => String(at + 1)).join(", "),
      }),
  ].filter((fact) => fact !== false);
  return h(
    "li",
    { class: part.conflict.length > 0 ? "part-conflicts" : "part" },
    h("strong", {}, part.what),
    h(
      "p",
      { class: "facts" },
      facts.map((fact) => h("span", {}, fact)),
    ),
    part.conflict.length > 0 &&
      h(
        "p",
        { class: "conflict" },
        fill(S.draft.partConflict, { paths: part.conflict.join(", ") }),
      ),
  );
}

/** The fan-out as it stands: read only until the person agrees it, so a
 *  suggestion is never mistaken for work that has started. */
function parts(draft: DraftView): Child {
  if (draft.parts.length === 0) {
    return h(
      "section",
      { class: "parts" },
      h("h2", {}, S.draft.parts),
      h("p", { class: "quiet" }, S.draft.partNone),
    );
  }
  return h(
    "section",
    { class: "parts" },
    h("h2", {}, S.draft.parts),
    h("p", { class: "quiet" }, count(S.draft.partsCount, draft.parts.length)),
    h(
      "ol",
      {},
      draft.parts.map((part, index) => partRow(index, part)),
    ),
  );
}

function draftCard(view: CardView, draft: DraftView, send: Send, request: string): VNode {
  return h(
    "div",
    { class: "draft-card" },
    h("h1", {}, view.what),
    h(
      "div",
      { class: "draft-grid" },
      h(
        "div",
        { class: "conversation" },
        logSection(view, S.draft.conversation, conversationLines(view, draft)),
        answer(view, draft, send, request),
      ),
      h(
        "div",
        { class: "draft-panel" },
        brief(view),
        needs(view),
        doers(view, draft, send),
        way(view, draft),
        parts(draft),
        draftMoves(view, draft, send),
      ),
    ),
    explain(view, send),
    links(S.card.waitsOn, "on", view.waits_on, null),
  );
}

/** A card whose run failed says so, and offers the try again that writes a
 *  new card with the same work. */
function failed(card: CardView, send: Send): Child {
  if (card.state !== "released" || card.result !== undefined) return null;
  return h(
    "section",
    { class: "failed" },
    h("h2", {}, S.card.failed),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        {
          type: "button",
          id: `retry-${card.number}`,
          on: { click: () => send({ kind: "retry", card: card.number }) },
        },
        S.card.retry,
      ),
    ),
  );
}

/** One box that answers what a card asks: its ids' prefix, its label, its
 *  button, and the answer to start from, when one is kept. */
type AnswerBox = { prefix: string; label: string; button: string; kept?: string };

/** The form that sends the person's answer for a card, under a request key
 *  that changes once it is sent. A box that starts from a kept answer keeps
 *  its text after sending, so an answer that did not arrive is not lost. */
function answerForm(view: CardView, send: Send, request: string, box: AnswerBox): VNode {
  const line = `${box.prefix}-text-${view.number}`;
  const submit: Handler = (event) => {
    event.preventDefault();
    const fields = event.currentTarget as Fields;
    const [text] = named(fields, "text");
    if (!text) return;
    if (isBlank(text)) {
      text.focus();
      return;
    }
    const key = fields.dataset?.request ?? request;
    send({ kind: "answer", card: view.number, text: text.value, request: key });
    if (box.prefix === "answer") text.value = "";
    if (fields.dataset) fields.dataset.request = crypto.randomUUID();
  };
  return h(
    "form",
    {
      id: `${box.prefix}-${view.number}`,
      novalidate: true,
      "data-request": request,
      on: { submit },
    },
    h("label", { for: line }, box.label),
    h("input", {
      id: line,
      name: "text",
      type: "text",
      "aria-required": "true",
      value: box.kept,
    }),
    h(
      "p",
      { class: "buttons" },
      h("button", { type: "submit", id: `${box.prefix}-send-${view.number}` }, box.button),
    ),
  );
}

/** The question the card's character stopped on, with the box that answers
 *  it: the answer starts the character again. */
function asked(view: CardView, send: Send, request: string): Child {
  if (view.asked === undefined) return null;
  return h(
    "section",
    { class: "asked" },
    h("h2", {}, S.card.asked),
    h("p", { class: "question" }, view.asked),
    answerForm(view, send, request, {
      prefix: "answer",
      label: S.card.answer,
      button: S.card.answerSend,
    }),
  );
}

/** The record the card was sent to a weave as, once it has come to rest or
 *  has come back for an answer: how it rests, the state it rests in, the
 *  weave's `why` for that state, and the record's fields. The fields are the
 *  result of a finished record and the reasons of a returned one; a
 *  forwarded record says in words that the weave forwarded it. Every word of
 *  the state, the `why` and the fields is the running weave's, so it is
 *  drawn as text and never as markup, a link or a path (`WEAVE-rest-finished`,
 *  `WEAVE-rest-failed`, `WEAVE-rest-returned`, `WEAVE-rest-forwarded`,
 *  `WEAVE-rest-none`, `WEAVE-shown-as-text`). While the card asks, the box under them sends the
 *  person's answer, which goes back to the weave as a patch; an answer that
 *  did not arrive stays in the box, with the reason (`WEAVE-answer`,
 *  `WEAVE-answer-failed`). */
function record(view: CardView, send: Send, request: string): Child {
  const record = view.weave;
  if (record === undefined) return null;
  const asks = record.asks === true;
  if (!(asks || record.rested === true)) return null;
  // A state that says no `rests` has no kind: the card shows its name and
  // the fields as they are (`WEAVE-rest-none`).
  const rest = asks ? "returned" : (record.rest ?? "none");
  const fields = record.fields ?? [];
  return h(
    "section",
    { class: "record" },
    h("h2", {}, S.card.record.rest[rest]),
    rest === "forwarded" && h("p", {}, S.card.record.forwarded),
    record.state !== undefined &&
      h("p", { class: "quiet" }, fill(S.card.record.state, { state: record.state })),
    (record.why !== undefined || rest !== "none") &&
      h("p", { class: "reason" }, record.why ?? S.card.record.noWhy),
    fields.length > 0 && h("p", { class: "quiet" }, S.card.record.fields[rest]),
    fields.length > 0 &&
      h(
        "dl",
        { class: "facts" },
        fields.flatMap((field) => fact(field.name, field.text)),
      ),
    record.fields_more > 0 &&
      h("p", { class: "quiet" }, count(S.card.record.fieldsMore, record.fields_more)),
    asks &&
      record.trouble !== undefined &&
      h(
        "p",
        { class: "trouble", role: "alert" },
        fill(S.card.record.answerFailed, { reason: record.trouble }),
      ),
    asks &&
      answerForm(view, send, request, {
        prefix: "record-answer",
        label: S.card.record.answer,
        button: S.card.record.answerSend,
        ...(record.answer === undefined ? {} : { kept: record.answer }),
      }),
  );
}

/** The name a person reads for a weave, from the weaves the view holds; the
 *  id itself for a weave the person has since removed. */
const weaveName = (view: CardView, id: string): string =>
  view.weaves?.find((one) => one.id === id)?.name ?? id;

/** What a card that waits says. A card that waits on its record in a weave
 *  waits on the weave: it names the weave, the state the record was last
 *  read in with the weave's `why` for it, and why the last read failed, each
 *  when known and each as text (`WEAVE-ask-moving`, `WEAVE-ask-trouble`,
 *  `WEAVE-shown-as-text`). A card that asks the person about its record says
 *  so in the record's own block. Any other wait is on a reply from outside. */
function waits(view: CardView): Child {
  if (!view.waiting || view.weave?.asks === true) return null;
  const record = view.weave;
  if (record?.waits !== true) return h("p", { class: "quiet" }, S.card.waiting);
  return h(
    "section",
    { class: "record-waits" },
    h(
      "p",
      { class: "quiet" },
      fill(S.card.record.waiting, { weave: weaveName(view, record.weave) }),
    ),
    record.state !== undefined &&
      h("p", { class: "quiet" }, fill(S.card.record.waitingState, { state: record.state })),
    record.why !== undefined && h("p", { class: "reason" }, record.why),
    record.trouble !== undefined &&
      h("p", { class: "trouble" }, fill(S.card.record.readFailed, { reason: record.trouble })),
  );
}

/** What a gate that failed said last, as it said it (`GATE-run`). */
function gateSaid(view: CardView): Child {
  if (view.gate?.outcome !== "red") return null;
  return h(
    "section",
    {},
    h("h2", {}, S.card.gateSaid),
    h("pre", { class: "change" }, view.gate.log_tail),
  );
}

/** What the card's branch changes in its folder, as git wrote it
 *  (`RUN-change-shown`), and a line that says so when the text was cut. */
function change(view: CardView): Child {
  if (view.change === undefined) return null;
  return h(
    "section",
    {},
    h("h2", {}, S.card.change),
    h("pre", { class: "change" }, view.change.text),
    view.change.more && h("p", { class: "quiet" }, S.card.changeMore),
  );
}

/** What an added card says while it has not gone into its first weave, or
 *  did not come through it: its doer has not started, and what the person
 *  can do (`WEAVE-first-view`). On its way and through, the record says it. */
function firstWeave(view: CardView): Child {
  const first = view.first;
  if (first === undefined || view.waiting) return null;
  const names = { weave: first.name, doer: who(view.doer) };
  if (first.stands === "ahead") {
    return h("p", { class: "quiet" }, fill(S.card.first.ahead, names));
  }
  if (first.stands !== "stopped") return null;
  return h("p", { class: "trouble", role: "alert" }, fill(S.card.first.stopped, names));
}

/** The control that sends the card to one of the weaves the person has
 *  added (`WEAVE-send-intent`). It shows only when there is a weave and the
 *  view knows no reason the send would be refused: the card does not wait,
 *  and no character is at work on it. */
function sendToWeave(view: CardView, send: Send): Child {
  const weaves = view.weaves ?? [];
  const busy = view.waiting || view.run === "working" || view.run === "asks";
  if (weaves.length === 0 || busy) return null;
  const pick = `send-weave-pick-${view.number}`;
  const submit: Handler = (event) => {
    event.preventDefault();
    const [weave] = named(event.currentTarget as Fields, "weave");
    if (!weave || isBlank(weave)) return;
    send({ kind: "send-to-weave", card: view.number, weave: weave.value });
  };
  return h(
    "section",
    { class: "send-to-weave" },
    h("h2", {}, S.card.sendToWeave.heading),
    h(
      "form",
      { id: `send-weave-${view.number}`, novalidate: true, on: { submit } },
      h("label", { for: pick }, S.card.sendToWeave.weave),
      h(
        "select",
        { id: pick, name: "weave" },
        weaves.map((one) => h("option", { value: one.id }, one.name)),
      ),
      h(
        "p",
        { class: "buttons" },
        h(
          "button",
          { type: "submit", id: `send-weave-send-${view.number}` },
          S.card.sendToWeave.send,
        ),
      ),
    ),
  );
}

/** The parts a card broke into, with how many are accepted: the rollup the
 *  person returns to after answering a fan-out. */
function rollup(parts: readonly CardLink[]): VNode {
  const done = parts.filter((part) => part.state === "accepted").length;
  return h(
    "section",
    { class: "rollup" },
    h("h2", {}, S.card.parts),
    h("p", { class: "quiet" }, fill(S.card.partsDone.other, { n: done, all: parts.length })),
    h(
      "ol",
      {},
      parts.map((part) =>
        h(
          "li",
          { class: part.state },
          h(
            "a",
            {
              id: `card-${part.number}`,
              href: toFragment({ kind: "card", number: part.number }),
              "data-card": String(part.number),
            },
            part.what,
          ),
          h("span", { class: "quiet" }, S.state[part.state]),
        ),
      ),
    ),
  );
}

export function card(view: CardView, send: Send, request: string): VNode {
  const draft = view.draft;
  if (draft !== undefined) return draftCard(view, draft, send, request);
  return h(
    "div",
    { class: "card" },
    h("h1", {}, view.what),
    view.owed && h("p", {}, h("strong", { class: "owed" }, S.owed[view.owed])),
    asked(view, send, request),
    record(view, send, request),
    waits(view),
    firstWeave(view),
    failed(view, send),
    brief(view),
    needs(view),
    facts(view),
    view.parts.length > 0 && rollup(view.parts),
    explain(view, send),
    words(S.card.result, view.result),
    change(view),
    gateSaid(view),
    words(S.card.offer, view.offer),
    moves(view, send),
    report(view, send),
    sendToWeave(view, send),
    proposals(view, send),
    links(
      S.card.waitsOn,
      "on",
      view.waits_on,
      view.ready === "waits" && h("p", { class: "quiet" }, S.card.waits),
    ),
    links(S.card.waitedBy, "by", view.waited_by, null),
    inFlight(view),
    log(view),
    past(view),
  );
}
