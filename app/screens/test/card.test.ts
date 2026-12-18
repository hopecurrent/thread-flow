// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "vitest";
import type { CardView } from "../../generated/CardView.ts";
import type { VNode } from "../src/h.ts";
import { card } from "../src/screens/card.ts";
import { S, cost, fill, when, who } from "../src/strings.ts";
import {
  byTag,
  click,
  control,
  field,
  fieldsOf,
  happening,
  nameOf,
  recorder,
  REQUEST,
  textOf,
  times,
} from "./tree.ts";
import {
  cardCharacterRunning,
  cardDraftAsking,
  cardDraftPlain,
  cardExplaining,
  cardLinks,
  cardPerson,
  cardWaiting,
  cardYesToWork,
} from "./views.ts";

const plain = (view: CardView): VNode => card(view, () => {}, REQUEST);
/** The value beside a term in the card's facts. */
const factOf = (root: VNode, term: string): string | undefined => {
  const dl = byTag(root, "dl")[0]!;
  const at = dl.children.findIndex((child) => typeof child === "object" && textOf(child) === term);
  const dd = dl.children[at + 1];
  return at < 0 || typeof dd !== "object" ? undefined : textOf(dd);
};
const section = (root: VNode, heading: string): VNode | undefined =>
  byTag(root, "section").find((s) => textOf(byTag(s, "h2")[0]!) === heading);
const buttons = (root: VNode): string[] => byTag(root, "button").map((b) => nameOf(root, b));

test("the card's work is its one h1, written once, with no title added", () => {
  for (const view of [cardYesToWork, cardPerson, cardCharacterRunning, cardLinks]) {
    const root = plain(view);
    assert.deepEqual(byTag(root, "h1").map(textOf), [view.what]);
    assert.equal(times(root, view.what), 1);
  }
});

test("a card that made model requests says what it cost", () => {
  assert.equal(factOf(plain(cardCharacterRunning), S.card.cost), cost(cardCharacterRunning.cost!));
});

test("a card that made no model request says no cost", () => {
  assert.equal(factOf(plain(cardYesToWork), S.card.cost), undefined);
});

test("the card says its state", () => {
  assert.equal(factOf(plain(cardYesToWork), S.card.state), S.state["reported-done"]);
});

test("the card says who does it and who asked", () => {
  const root = plain(cardYesToWork);
  assert.equal(factOf(root, S.card.doer), "Rowan");
  assert.equal(factOf(root, S.card.requester), S.person);
  const mine = plain(cardPerson);
  assert.equal(factOf(mine, S.card.doer), S.person);
  assert.equal(factOf(mine, S.card.requester), "Rowan");
});

test("the card says when it was added, in a time element holding the core's own time", () => {
  const time = byTag(byTag(plain(cardYesToWork), "dl")[0]!, "time");
  assert.equal(time.length, 1);
  assert.equal(time[0]!.attrs.datetime, "2026-11-20T09:15:00Z");
  assert.equal(textOf(time[0]!), when("2026-11-20T09:15:00Z"));
});

test("the card lists the larger tasks it belongs to, nearest first", () => {
  const root = plain(cardPerson);
  const dl = byTag(root, "dl")[0]!;
  assert.deepEqual(byTag(dl, "li").map(textOf), cardPerson.lineage);
});

test("a card with no lineage does not mention one", () => {
  assert.equal(factOf(plain(cardYesToWork), S.card.lineage), undefined);
});

test("the card shows the result when there is one", () => {
  const result = section(plain(cardYesToWork), S.card.result);
  assert.ok(result);
  assert.equal(textOf(byTag(result, "p")[0]!), cardYesToWork.result);
  assert.equal(section(plain(cardPerson), S.card.result), undefined);
});

test("the card shows the terms offered while a counter stands", () => {
  const offer = section(plain(cardLinks), S.card.offer);
  assert.ok(offer);
  assert.equal(textOf(byTag(offer, "p")[0]!), cardLinks.offer);
  assert.equal(section(plain(cardYesToWork), S.card.offer), undefined);
});

test("the card says what it needs from the person, once", () => {
  assert.equal(times(plain(cardYesToWork), S.owed["yes-to-work"]), 1);
  assert.equal(times(plain(cardPerson), S.owed.answer), 1);
  assert.equal(times(plain(cardCharacterRunning), S.owed["yes-to-action"]), 1);
  assert.equal(times(plain(cardLinks), S.owed["yes-to-terms"]), 1);
});

test("the card lists what it waits on as links named by each card's work, with its state", () => {
  const on = section(plain(cardLinks), S.card.waitsOn);
  assert.ok(on);
  assert.deepEqual(
    byTag(on, "li").map((li) => [
      textOf(byTag(li, "a")[0]!),
      byTag(li, "a")[0]!.attrs.href,
      textOf(byTag(li, "span")[0]!),
    ]),
    [
      ["Draft the invitation", "#card/12", S.state.promised],
      ["Choose the room for the gathering", "#card/8", S.state.requested],
    ],
  );
});

test("the card lists the cards that wait on it the same way", () => {
  const by = section(plain(cardLinks), S.card.waitedBy);
  assert.ok(by);
  assert.deepEqual(
    byTag(by, "a").map((a) => [textOf(a), a.attrs.href]),
    [
      ["Summarise the replies", "#card/14"],
      ["Print the name badges", "#card/15"],
    ],
  );
});

test("a card that waits says so beside what it waits on", () => {
  assert.equal(times(plain(cardLinks), S.card.waits), 1);
  assert.equal(times(plain(cardPerson), S.card.waits), 0);
});

test("a card with no links either way shows neither list", () => {
  const root = plain(cardPerson);
  assert.equal(section(root, S.card.waitsOn), undefined);
  assert.equal(section(root, S.card.waitedBy), undefined);
});

test("the card has a button for each move the core allows, in the core's order", () => {
  const moves = (view: CardView) => buttons(plain(view)).filter((b) => b !== S.card.explain.button);
  assert.deepEqual(moves(cardYesToWork), [S.card.move.accept, S.card.move.reject]);
  assert.deepEqual(moves(cardLinks), [S.card.move.accept, S.card.move.withdraw]);
});

test("every move has its own word in the catalog", () => {
  const words = Object.values(S.card.move);
  assert.equal(new Set(words).size, 6);
});

test("each move's button sends that move for this card", () => {
  const view: CardView = {
    ...cardYesToWork,
    actions: ["promise", "decline", "release", "withdraw", "accept", "reject"],
  };
  for (const action of view.actions) {
    const { sent, send } = recorder();
    click(control(card(view, send, REQUEST), "button", S.card.move[action]));
    assert.deepEqual(sent, [{ kind: "move", card: 5, action }]);
  }
});

test("a card the person may report on has a labelled textarea for the result", () => {
  const root = plain(cardPerson);
  const area = byTag(root, "textarea");
  assert.equal(area.length, 1);
  assert.equal(nameOf(root, area[0]!), S.card.report.label);
});

test("the report button sends the result as written", () => {
  const { sent, send } = recorder();
  const form = byTag(card(cardPerson, send, REQUEST), "form")[0]!;
  const fields = fieldsOf(form);
  field(fields, "result-8").value = "The garden room, from six.";
  const event = happening(fields);
  form.on.submit?.(event);
  assert.ok(event.prevented);
  assert.deepEqual(sent, [{ kind: "report", card: 8, result: "The garden room, from six." }]);
});

test("an empty result sends nothing and the textarea takes the focus", () => {
  const { sent, send } = recorder();
  const form = byTag(card(cardPerson, send, REQUEST), "form")[0]!;
  const fields = fieldsOf(form);
  field(fields, "result-8").value = "  ";
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, []);
  assert.equal(field(fields, "result-8").focused, 1);
});

test("a card the person may not report on has no report form", () => {
  assert.equal(byTag(plain(cardYesToWork), "form").length, 0);
});

test("the card says what the character is doing", () => {
  assert.equal(factOf(plain(cardCharacterRunning), S.card.character), S.run.asks);
  assert.equal(factOf(plain(cardLinks), S.card.character), S.run.queued);
  assert.equal(factOf(plain(cardYesToWork), S.card.character), S.run.idle);
});

test("a card the person does, with no character on it, says nothing of a character", () => {
  assert.equal(factOf(plain(cardPerson), S.card.character), undefined);
});

test("the Stop button shows while the character works or asks, and sends stop", () => {
  for (const run of ["working", "asks"] as const) {
    const { sent, send } = recorder();
    click(control(card({ ...cardCharacterRunning, run }, send, REQUEST), "button", S.card.stop));
    assert.deepEqual(sent, [{ kind: "stop", card: 11 }]);
  }
});

test("there is no Stop button for any other activity", () => {
  for (const run of ["idle", "queued", "no-model", "host-down"] as const) {
    assert.ok(!buttons(plain({ ...cardCharacterRunning, run })).includes(S.card.stop), run);
  }
});

test("each proposal is a block with its summary and the kind of action in words", () => {
  const root = plain(cardCharacterRunning);
  const blocks = walkProposals(root);
  assert.equal(blocks.length, 2);
  assert.equal(textOf(byTag(blocks[0]!, "p")[0]!), cardCharacterRunning.proposals[0]!.summary);
  assert.ok(textOf(byTag(blocks[0]!, "p")[1]!).includes(S.kind["change-file"]));
  assert.ok(textOf(byTag(blocks[0]!, "p")[1]!).includes("write"));
  assert.ok(textOf(byTag(blocks[1]!, "p")[1]!).includes(S.kind.erase));
});

const walkProposals = (root: VNode): VNode[] =>
  byTag(root, "div").filter((div) => div.attrs.class === "proposal");

test("each proposal has an Allow and a Refuse button", () => {
  for (const block of walkProposals(plain(cardCharacterRunning))) {
    assert.deepEqual(byTag(block, "button").map(textOf), [
      S.card.decide.allow,
      S.card.decide.refuse,
    ]);
  }
});

test("Allow sends the person's yes for that proposal's question", () => {
  const { sent, send } = recorder();
  const block = walkProposals(card(cardCharacterRunning, send, REQUEST))[1]!;
  click(byTag(block, "button")[0]!);
  assert.deepEqual(sent, [{ kind: "decide", card: 11, ask: "q-42", decision: "allow" }]);
});

test("Refuse sends the person's no for that proposal's question", () => {
  const { sent, send } = recorder();
  const block = walkProposals(card(cardCharacterRunning, send, REQUEST))[0]!;
  click(byTag(block, "button")[1]!);
  assert.deepEqual(sent, [{ kind: "decide", card: 11, ask: "q-41", decision: "refuse" }]);
});

test("a proposal's buttons are named by their label and the proposal's summary", () => {
  const root = plain(cardCharacterRunning);
  const names = walkProposals(root).flatMap((block) =>
    byTag(block, "button").map((b) => nameOf(root, b)),
  );
  assert.equal(new Set(names).size, 4);
  assert.ok(names[0]!.startsWith(S.card.decide.allow));
  assert.ok(names[0]!.includes(cardCharacterRunning.proposals[0]!.summary));
  assert.ok(names[3]!.startsWith(S.card.decide.refuse));
  assert.ok(names[3]!.includes(cardCharacterRunning.proposals[1]!.summary));
});

test("two proposals with the same summary still have buttons with different names", () => {
  const twin = { ...cardCharacterRunning.proposals[0]!, ask: "q-43" };
  const root = plain({
    ...cardCharacterRunning,
    proposals: [cardCharacterRunning.proposals[0]!, twin],
  });
  const names = buttons(root);
  assert.equal(new Set(names).size, names.length);
});

test("a single proposal's buttons are named without a number", () => {
  const only = cardCharacterRunning.proposals[0]!;
  const root = plain({ ...cardCharacterRunning, proposals: [only] });
  assert.ok(buttons(root).includes(`${S.card.decide.allow}: ${only.summary}`));
});

/** A log line's writer and its words, as a person reads them. */
const saidBy = (li: VNode): string[] =>
  li.children.map((child) => (typeof child === "string" ? child : textOf(child)));

test("the log is an ol with each line's writer in words and its text", () => {
  const root = plain(cardCharacterRunning);
  const lines = byTag(byTag(root, "ol")[0]!, "li");
  assert.deepEqual(
    lines.map(saidBy),
    cardCharacterRunning.log.map((line) => [S.card.writer[line.writer], line.text]),
  );
});

test("a fault in the log is marked as one, in the catalog's words", () => {
  const fault = { writer: "fault", text: "Connection error." } as const;
  const root = plain({ ...cardCharacterRunning, log: [fault] });
  const line = byTag(byTag(root, "ol")[0]!, "li")[0]!;
  assert.equal(line.attrs["data-writer"], "fault");
  assert.deepEqual(byTag(line, "span").map(textOf), [S.card.writer.fault, "Connection error."]);
});

test("the log says in one line how many earlier lines it leaves out", () => {
  assert.equal(times(plain(cardCharacterRunning), "40 earlier lines not shown"), 1);
  assert.equal(
    times(plain({ ...cardCharacterRunning, log_more: 1 }), "1 earlier line not shown"),
    1,
  );
});

test("a card with no log shows none", () => {
  assert.equal(section(plain(cardPerson), S.card.log), undefined);
});

test("the card has a button that explains it, named in the catalog's words, and it sends explain", () => {
  const root = plain(cardPerson);
  const button = control(root, "button", S.card.explain.button);
  assert.equal(button.attrs.id, "explain");
  assert.equal(button.attrs.type, "button");
  assert.equal(button.attrs.disabled, undefined);
  const { sent, send } = recorder();
  click(control(card(cardPerson, send, REQUEST), "button", S.card.explain.button));
  assert.deepEqual(sent, [{ kind: "explain", card: cardPerson.number }]);
});

test("every card has the explain button, whatever its state", () => {
  for (const view of [cardYesToWork, cardPerson, cardCharacterRunning, cardLinks, cardExplaining]) {
    assert.equal(byTag(plain(view), "button").filter((b) => b.attrs.id === "explain").length, 1);
  }
});

test("while the card is being explained it says so, and the button waits", () => {
  const root = plain(cardExplaining);
  assert.equal(control(root, "button", S.card.explain.button).attrs.disabled, true);
  assert.equal(times(root, S.card.explain.running), 1);
  assert.equal(times(plain(cardPerson), S.card.explain.running), 0);
});

test("an explanation shows in the log under its own writer, in the catalog's word", () => {
  const items = byTag(
    byTag(plain(cardExplaining), "ol").find((ol) => ol.attrs.class === "log")!,
    "li",
  );
  assert.equal(items.length, 1);
  assert.equal(items[0]!.attrs["data-writer"], "explanation");
  assert.equal(textOf(byTag(items[0]!, "span")[0]!), S.card.writer.explanation);
  assert.equal(S.card.writer.explanation, "Explanation");
});

test("the explain button is never smaller than 44 by 44 CSS pixels", () => {
  const css = readFileSync(new URL("../src/screen.css", import.meta.url), "utf8");
  const rule = /(^|\n)button \{[^}]*\}/.exec(css)?.[0] ?? "";
  assert.match(rule, /min-width: var\(--tap\)/);
  assert.match(rule, /min-height: var\(--tap\)/);
  assert.match(css, /--tap: max\(44px, 2\.75rem\)/);
});

// A draft

const draft = cardDraftAsking;

test("a draft's title is its one h1", () => {
  const root = plain(draft);
  assert.deepEqual(byTag(root, "h1").map(textOf), [draft.what]);
  assert.equal(times(root, draft.what), 1);
});

test("a draft shows its brief and needs", () => {
  const root = plain(draft);
  const brief = section(root, S.card.brief);
  assert.ok(brief);
  assert.equal(textOf(byTag(brief, "p")[0]!), draft.brief);
  const needs = section(root, S.card.needs);
  assert.ok(needs);
  assert.deepEqual(byTag(needs, "li").map(textOf), draft.needs);
});

test("a draft's conversation is its log, and the open question is asked once", () => {
  const root = plain(draft);
  const said = section(root, S.draft.conversation);
  assert.ok(said);
  const expected = draft.log.slice(0, -1);
  assert.deepEqual(
    byTag(said, "li").map(saidBy),
    expected.map((line) => [S.card.writer[line.writer], line.text]),
  );
  const input = byTag(root, "input").find((i) => i.attrs.name === "text");
  assert.ok(input);
  assert.equal(nameOf(root, input), draft.draft?.asking);
  assert.equal(times(root, draft.draft?.asking ?? ""), 1);
});

test("a draft's answer line sends say with the card, the words and the form's key", () => {
  const { sent, send } = recorder();
  const root = card(draft, send, REQUEST);
  const form = byTag(root, "form")[0]!;
  const fields = fieldsOf(form);
  field(fields, `say-text-${draft.number}`).value = "On the 25th";
  form.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    { kind: "say", card: draft.number, text: "On the 25th", request: REQUEST },
  ]);
  assert.equal(field(fields, `say-text-${draft.number}`).value, "");
});

test("the next answer takes a key of its own", () => {
  const { sent, send } = recorder();
  const root = card(draft, send, REQUEST);
  const form = byTag(root, "form")[0]!;
  const fields = fieldsOf(form);
  for (const text of ["On the 25th", "At the hall"]) {
    field(fields, `say-text-${draft.number}`).value = text;
    form.on.submit?.(happening(fields));
  }
  assert.equal(sent.length, 2);
  assert.notEqual(
    sent[0]?.kind === "say" && sent[0].request,
    sent[1]?.kind === "say" && sent[1].request,
  );
});

test("every doer who can, and no doer yet, is a button, and each picks its doer", () => {
  const { sent, send } = recorder();
  const root = card(draft, send, REQUEST);
  click(control(root, "button", who({ kind: "person" })));
  click(control(root, "button", "Rowan"));
  click(control(root, "button", S.draft.nobody));
  assert.deepEqual(sent, [
    { kind: "pick-doer", card: draft.number, doer: { kind: "person" } },
    { kind: "pick-doer", card: draft.number, doer: { kind: "character", name: "Rowan" } },
    { kind: "pick-doer", card: draft.number, doer: { kind: "nobody" } },
  ]);
});

test("the suggested doer comes with its reason, and the person's pick is marked", () => {
  const root = plain(draft);
  const suggestion = draft.draft!.suggestion;
  assert.equal(
    times(root, fill(S.draft.suggested, { who: who(suggestion.doer), reason: suggestion.reason })),
    1,
  );
  assert.equal(control(root, "button", who({ kind: "person" })).attrs["aria-pressed"], "false");
  assert.equal(control(root, "button", "Rowan").attrs["aria-pressed"], "true");
  assert.equal(control(root, "button", S.draft.nobody).attrs["aria-pressed"], "false");
});

test("a draft adds on Add it, and starts over on Start over", () => {
  const { sent, send } = recorder();
  const root = card(draft, send, REQUEST);
  click(control(root, "button", S.draft.add));
  click(control(root, "button", S.draft.startOver));
  assert.deepEqual(sent, [
    { kind: "add-draft", card: draft.number },
    { kind: "move", card: draft.number, action: "withdraw" },
  ]);
});

test("a draft with no question keeps the plain way: a line to say more, and Add it works before it is ready", () => {
  const root = plain(cardDraftPlain);
  assert.equal(cardDraftPlain.draft?.asking, undefined);
  const input = byTag(root, "input").find((i) => i.attrs.name === "text");
  assert.ok(input);
  assert.equal(nameOf(root, input), S.draft.say);
  assert.equal(control(root, "button", S.draft.add).attrs.disabled, undefined);
  assert.equal(control(root, "button", S.draft.nobody).attrs["aria-pressed"], "true");
});

test("while the card maker thinks, the draft says so and the send waits", () => {
  const thinking = { ...draft, draft: { ...draft.draft!, thinking: true } };
  const root = plain(thinking);
  assert.equal(times(root, S.draft.thinking), 1);
  const sendButton = byTag(root, "button").find((button) => button.attrs.type === "submit");
  assert.ok(sendButton);
  assert.equal(sendButton.attrs.disabled, true);
});

test("while the card maker writes, its words so far show in place of Thinking, in no live region", () => {
  const writes = {
    ...draft,
    partial: "The party is on Saturday",
    draft: { ...draft.draft!, thinking: true },
  };
  const root = plain(writes);
  const words = byTag(root, "div").find((node) => node.attrs.class === "writing");
  assert.ok(words);
  assert.equal(textOf(words), "The party is on Saturday");
  assert.equal(words.attrs.role, undefined);
  assert.equal(words.attrs["aria-live"], undefined);
  assert.equal(times(root, S.draft.thinking), 0);
  assert.equal(times(root, S.draft.writing), 1);
});

test("a character's words so far show on its card while it works", () => {
  const writes = { ...cardCharacterRunning, partial: "I read the notes" };
  const words = byTag(plain(writes), "div").find((node) => node.attrs.class === "writing");
  assert.ok(words);
  assert.equal(textOf(words), "I read the notes");
});

test("a draft that has enough says so", () => {
  const ready = { ...draft, draft: { ...draft.draft!, ready: true } };
  assert.equal(times(plain(ready), S.draft.ready), 1);
});

test("a card that is not a draft shows its brief and needs under the title", () => {
  const root = plain(cardPerson);
  const brief = section(root, S.card.brief);
  assert.ok(brief);
  assert.equal(textOf(byTag(brief, "p")[0]!), cardPerson.brief);
  const needs = section(root, S.card.needs);
  assert.ok(needs);
  assert.deepEqual(byTag(needs, "li").map(textOf), cardPerson.needs);
});

test("a card with no brief or needs shows neither", () => {
  const root = plain(cardCharacterRunning);
  assert.equal(section(root, S.card.brief), undefined);
  assert.equal(section(root, S.card.needs), undefined);
});

test("a card maker's tool call and its result stay out of the talk", () => {
  const call = { writer: "character" as const, text: 'draft {"title":"Invite guests"}' };
  const read = { writer: "character" as const, text: 'read {"path":""}' };
  const result = { writer: "tool" as const, text: "the file's whole contents" };
  const withCall = { ...draft, log: [draft.log[0]!, call, ...draft.log.slice(1)] };
  assert.equal(times(plain(withCall), call.text), 0);
  const withRead = {
    ...draft,
    log: [draft.log[0]!, read, result, ...draft.log.slice(1)],
  };
  assert.equal(times(plain(withRead), read.text), 0);
  assert.equal(times(plain(withRead), result.text), 0);
  const card = { ...cardCharacterRunning, log: [call, ...cardCharacterRunning.log] };
  assert.equal(times(plain(card), call.text), 0);
  const normal = { ...cardCharacterRunning, log: [read, result, ...cardCharacterRunning.log] };
  assert.equal(times(plain(normal), read.text), 1);
  assert.equal(times(plain(normal), result.text), 1);
  const made = {
    ...cardPerson,
    history: [
      {
        at: "2026-11-23T02:00:00Z",
        who: { kind: "person" as const },
        event: { kind: "drafted" as const },
        doer_event: false,
      },
    ],
    log: [read, result],
  };
  assert.equal(times(plain(made), read.text), 0);
  assert.equal(times(plain(made), result.text), 0);
});

test("a card that waits on a reply from outside says so", () => {
  const drawn = plain(cardWaiting);
  const line = byTag(drawn, "p").find((node) => textOf(node) === S.card.waiting);
  assert.ok(line, "the waiting line is drawn");
  assert.equal(line.attrs.class, "quiet");
  assert.equal(times(drawn, S.card.waiting), 1, "written once");
});

test("a card that does not wait says nothing about waiting", () => {
  for (const view of [cardYesToWork, cardPerson, cardCharacterRunning]) {
    assert.equal(times(plain(view), S.card.waiting), 0);
  }
});
