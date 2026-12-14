// SPDX-License-Identifier: LicenseRef-Proprietary
// The screen of one weave (`specs/11-weaves.md`, `WEAVE-view`,
// `WEAVE-view-bounds`, `WEAVE-view-trouble`, `WEAVE-shown-as-text`,
// `WEAVE-no-names`), and the way to it from its row in Settings.
import assert from "node:assert/strict";
import { test } from "vitest";
import type { RestName } from "../../generated/RestName.ts";
import type { WeaveStateRow } from "../../generated/WeaveStateRow.ts";
import type { View } from "../../generated/View.ts";
import type { VNode } from "../src/h.ts";
import { toRef } from "../src/route.ts";
import { weave } from "../src/screens/weave.ts";
import { fill, S, when } from "../src/strings.ts";
import { rendered } from "./draw.ts";
import { byTag, draw, READ_ATTRS, textOf, texts, walk } from "./tree.ts";
import {
  settingsViewFixture,
  weaveFaultFixture,
  weaveTroubleFixture,
  weaveViewFixture,
} from "./views.ts";

type WeaveScreen = Extract<View, { kind: "weave" }>;

const root = weave(weaveViewFixture);
const sections = byTag(root, "section");

/** The section of the state at `place` in the fixture. */
const sectionOf = (place: number): VNode => sections[place]!;

/** A weave of one state, which is its start. */
const ofOne = (state: Partial<WeaveStateRow>, view: Partial<WeaveScreen> = {}): WeaveScreen => ({
  kind: "weave",
  id: "one",
  name: "One",
  start: "glimmer",
  states: [{ name: "glimmer", records: [], more: false, ...state }],
  ...view,
});

/** Words a weave might write to be taken for markup, a link or a path. */
const HOSTILE = '<a href="/etc/passwd" onclick="x()">[run](javascript:x)</a> ../../up';

test("WEAVE-view: the screen is headed by the weave's name, then says its why", () => {
  assert.deepEqual(byTag(root, "h1").map(textOf), [weaveViewFixture.name]);
  assert.ok(texts(root).includes(weaveViewFixture.why!), textOf(root));
});

test("WEAVE-view: a weave that says no why says so in the catalog's words", () => {
  const drawn = weave(ofOne({}));
  assert.ok(texts(drawn).includes(S.weave.noWhy), textOf(drawn));
});

test("WEAVE-view: every state is a section, in the order the weave writes them, under its name", () => {
  assert.deepEqual(
    sections.map((one) => byTag(one, "h3").map(textOf)),
    weaveViewFixture.states.map((one) => [one.name]),
  );
});

test("WEAVE-view: the headings go down one level at a time", () => {
  assert.deepEqual(
    byTag(root, "h1", "h2", "h3", "h4", "h5", "h6").map((one) => one.tag),
    ["h1", "h2", ...weaveViewFixture.states.map(() => "h3")],
  );
  assert.deepEqual(byTag(root, "h2").map(textOf), [S.weave.states]);
});

test("WEAVE-view: a state says its why, and a state with none says nothing in its place", () => {
  assert.ok(texts(sectionOf(0)).includes(weaveViewFixture.states[0]!.why!));
  assert.deepEqual(texts(byTag(weave(ofOne({})), "section")[0]!), [
    "glimmer",
    S.weave.start,
    S.weave.noRest,
    S.weave.noRecord,
  ]);
});

test.each<[RestName, string]>([
  ["finished", S.weave.rest.finished],
  ["failed", S.weave.rest.failed],
  ["returned", S.weave.rest.returned],
  ["forwarded", S.weave.rest.forwarded],
])("WEAVE-view: a state that rests as %s says so in plain words", (rest, words) => {
  const drawn = weave(ofOne({ rest }));
  assert.ok(texts(drawn).includes(words), textOf(drawn));
  assert.ok(!texts(drawn).includes(S.weave.noRest), textOf(drawn));
});

test("WEAVE-view: a state that says no rest says that the weave says nothing", () => {
  const drawn = weave(ofOne({}));
  assert.ok(texts(drawn).includes(S.weave.noRest), textOf(drawn));
});

test("WEAVE-view: the four kinds of rest and nothing said are five different sentences", () => {
  const said = [...Object.values(S.weave.rest), S.weave.noRest];
  assert.equal(new Set(said).size, 5);
});

test("WEAVE-view: the start is marked, and no other state is", () => {
  assert.deepEqual(
    sections.map((one) => texts(one).includes(S.weave.start)),
    weaveViewFixture.states.map((one) => one.name === weaveViewFixture.start),
  );
  assert.equal(sections.filter((one) => texts(one).includes(S.weave.start)).length, 1);
});

test("WEAVE-view: a record is shown by its id and since when it is in the state", () => {
  const held = weaveViewFixture.states[0]!.records;
  const items = byTag(sectionOf(0), "li");
  assert.deepEqual(
    items.map((item) => texts(item)),
    held.map((one) => [one.id, S.weave.since, when(one.since)]),
  );
  assert.deepEqual(
    byTag(sectionOf(0), "time").map((time) => time.attrs.datetime),
    held.map((one) => one.since),
  );
});

test("WEAVE-view: a state that holds no record says so", () => {
  const empty = sectionOf(3);
  assert.equal(byTag(empty, "li").length, 0);
  assert.ok(texts(empty).includes(S.weave.noRecord), textOf(empty));
});

test("WEAVE-view-bounds: a state with more records than are shown says so, and does not say it holds none", () => {
  const over = sectionOf(1);
  assert.ok(weaveViewFixture.states[1]!.more);
  assert.ok(texts(over).includes(S.weave.more), textOf(over));
  assert.ok(!texts(over).includes(S.weave.noRecord), textOf(over));
  assert.equal(byTag(over, "ul").length, 0);
});

test("WEAVE-view-bounds: a state that shows every record does not say it has more", () => {
  assert.ok(!texts(sectionOf(0)).includes(S.weave.more), textOf(sectionOf(0)));
});

test("WEAVE-view-trouble: a weave in trouble is its name and one plain sentence with the reason", () => {
  const drawn = weave(weaveTroubleFixture);
  assert.deepEqual(byTag(drawn, "h1").map(textOf), [weaveTroubleFixture.name]);
  assert.deepEqual(texts(drawn), [
    weaveTroubleFixture.name,
    S.weave.settings,
    fill(S.weave.trouble, { reason: weaveTroubleFixture.trouble! }),
  ]);
});

test("WEAVE-view-trouble: a weave in trouble shows no state and no heading for them", () => {
  const drawn = weave(weaveTroubleFixture);
  assert.equal(byTag(drawn, "section", "h2", "h3").length, 0);
});

test("WEAVE-shown-as-text: the weave's words are text children and stand in no attribute", () => {
  const drawn = weave(
    ofOne(
      { name: HOSTILE, why: HOSTILE, records: [{ id: HOSTILE, since: "2026-11-21T12:00:00Z" }] },
      { why: HOSTILE, start: HOSTILE },
    ),
  );
  const inAttributes = walk(drawn).flatMap((node) =>
    Object.values(node.attrs).filter((value) => typeof value === "string" && value.includes("up")),
  );
  assert.deepEqual(inAttributes, []);
  assert.equal(texts(drawn).filter((text) => text === HOSTILE).length, 4);
  assert.deepEqual(
    READ_ATTRS.flatMap((name) => walk(drawn).filter((node) => node.attrs[name] !== undefined)),
    [],
  );
});

test("WEAVE-shown-as-text: the weave's words reach the page escaped, as no element of their own", () => {
  const html = rendered(ofOne({ name: HOSTILE, why: HOSTILE }, { why: HOSTILE, start: HOSTILE }));
  assert.ok(!html.includes('<a href="/etc/passwd"'), html);
  assert.ok(html.includes("&lt;a href="), html);
});

test("WEAVE-shown-as-text: a trouble's reason is text in the sentence and no element of its own", () => {
  const html = rendered({ ...weaveTroubleFixture, trouble: HOSTILE });
  assert.ok(!html.includes('<a href="/etc/passwd"'), html);
  assert.ok(html.includes("&lt;a href="), html);
});

test("WEAVE-shown-as-text: the screen's one link goes to Settings, and nothing of the weave is a link", () => {
  const links = byTag(root, "a");
  assert.deepEqual(
    links.map((link) => [link.attrs.id, link.attrs.href, textOf(link)]),
    [["weave-settings", "#settings", S.weave.settings]],
  );
  assert.equal(byTag(root, "button", "input", "textarea", "form").length, 0);
});

test("WEAVE-no-names: a state is marked as the start by the view's start alone", () => {
  const moved = weave({ ...weaveViewFixture, start: weaveViewFixture.states[4]!.name });
  assert.deepEqual(
    byTag(moved, "section").map((one) => texts(one).includes(S.weave.start)),
    [false, false, false, false, true, false],
  );
});

test("WEAVE-view: a weave's row in Settings has a link, named for the weave, to its screen", () => {
  const settings = draw(settingsViewFixture);
  const links = byTag(settings, "a").filter((link) => String(link.attrs.id).startsWith("weave-"));
  assert.deepEqual(
    links.map((link) => [link.attrs.id, textOf(link), toRef(String(link.attrs.href))]),
    settingsViewFixture.weaves.map((one) => [
      `weave-open-${one.id}`,
      fill(S.settings.openWeave, { name: one.name }),
      { kind: "weave", id: one.id },
    ]),
  );
});

test("WEAVE-runs-fault: a weave Thread Flow did not start shows why on its own screen, as plain text", () => {
  const drawn = weave(weaveFaultFixture);
  const why = byTag(drawn, "p").filter((one) => one.attrs.class === "why");
  assert.deepEqual(why.map(textOf), [
    weaveFaultFixture.fault,
    fill(S.weave.trouble, { reason: weaveFaultFixture.trouble! }),
  ]);
});

test("WEAVE-runs-fault: a weave with no fault shows none on its own screen", () => {
  assert.equal(texts(weave(weaveTroubleFixture)).includes(weaveFaultFixture.fault!), false);
});

test("WEAVE-shown-as-text: a fault's words are text, never markup or a link", () => {
  const html = rendered({ ...weaveFaultFixture, fault: "<b>x</b> [go](file:///tmp/x)" });
  assert.ok(html.includes("&lt;b&gt;x&lt;/b&gt;"), html);
  assert.ok(!html.includes('href="file:'), html);
});
