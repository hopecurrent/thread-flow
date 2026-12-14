// SPDX-License-Identifier: LicenseRef-Proprietary
// The Settings screen: adding a provider, cloning a character, testing a
// provider, assigning a role, and adding, testing, and removing a mailbox or
// a weave (`WEAVE-settings`), each one intent.
import assert from "node:assert/strict";
import { test } from "vitest";
import { byTag, click, field, fieldsOf, happening, recorder, textOf, texts } from "./tree.ts";
import { draw } from "./tree.ts";
import { settingsViewFixture } from "./views.ts";

const form = (id: string, send: Parameters<typeof draw>[1]) => {
  const root = draw(settingsViewFixture, send);
  const found = byTag(root, "form").find((one) => one.attrs.id === id);
  assert.ok(found, id);
  return fieldsOf(found);
};

test("the provider form sends one add-provider intent", () => {
  const { sent, send } = recorder();
  const fields = form("provider-add", send);
  field(fields, "provider-id").value = "mine";
  field(fields, "provider-label").value = "Mine";
  field(fields, "provider-url").value = "https://example.invalid/v1";
  field(fields, "provider-key").value = "MINE_KEY";
  field(fields, "provider-models").value = "small, large";
  const event = happening(fields);
  const add = byTag(draw(settingsViewFixture, send), "form").find(
    (one) => one.attrs.id === "provider-add",
  );
  add?.on.submit?.(event);
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-provider",
        profile: {
          id: "mine",
          label: "Mine",
          baseUrl: "https://example.invalid/v1",
          keyEnv: ["MINE_KEY"],
          baseEnv: [],
          models: ["small", "large"],
          hosted: false,
          enabled: true,
        },
      },
    },
  ]);
});

test("the clone form sends one clone-character intent", () => {
  const { sent, send } = recorder();
  const fields = form("character-clone", send);
  field(fields, "clone-id").value = "writer";
  field(fields, "clone-name").value = "Writer";
  field(fields, "clone-provider").value = "local";
  field(fields, "clone-model").value = "small";
  const root = draw(settingsViewFixture, send);
  const clone = byTag(root, "form").find((one) => one.attrs.id === "character-clone");
  clone?.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "clone-character",
        template: "assistant",
        id: "writer",
        name: "Writer",
        provider: "local",
        model: "small",
      },
    },
  ]);
});

test("a provider's test button sends the test", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const testButton = byTag(root, "button").find((one) => one.attrs.id === "provider-test-local");
  assert.ok(testButton);
  click(testButton);
  assert.deepEqual(sent, [{ kind: "settings", op: { kind: "test-provider", id: "local" } }]);
});

test("a character's role button sends the assignment", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const role = byTag(root, "button").find((one) => one.attrs.id === "role-explainer-scribe");
  assert.ok(role);
  click(role);
  assert.deepEqual(sent, [
    { kind: "settings", op: { kind: "assign-role", role: "explainer", character: "Scribe" } },
  ]);
});

test("the mailbox form sends one add-mailbox intent", () => {
  const { sent, send } = recorder();
  const fields = form("mailbox-add", send);
  field(fields, "mailbox-id").value = "work";
  field(fields, "mailbox-label").value = "Work";
  field(fields, "mailbox-address").value = "work@example.invalid";
  field(fields, "mailbox-path").value = "/mail/work";
  const root = draw(settingsViewFixture, send);
  const add = byTag(root, "form").find((one) => one.attrs.id === "mailbox-add");
  add?.on.submit?.(happening(fields));
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-mailbox",
        mailbox: {
          id: "work",
          label: "Work",
          address: "work@example.invalid",
          kind: "maildir",
          path: "/mail/work",
          enabled: true,
        },
      },
    },
  ]);
});

test("a mailbox's test button sends the test", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const testButton = byTag(root, "button").find((one) => one.attrs.id === "mailbox-test-work");
  assert.ok(testButton);
  click(testButton);
  assert.deepEqual(sent, [{ kind: "settings", op: { kind: "test-mailbox", id: "work" } }]);
});

test("a mailbox's remove button sends the removal", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const remove = byTag(root, "button").find((one) => one.attrs.id === "mailbox-remove-work");
  assert.ok(remove);
  click(remove);
  assert.deepEqual(sent, [{ kind: "settings", op: { kind: "remove-mailbox", id: "work" } }]);
});

const weaveItem = (id: string) => {
  const found = byTag(draw(settingsViewFixture), "li").find((one) => one.attrs.id === id);
  assert.ok(found, id);
  return found;
};

const sentByTheWeaveForm = (fill: (fields: ReturnType<typeof form>) => void) => {
  const { sent, send } = recorder();
  const fields = form("weave-add", send);
  fill(fields);
  const add = byTag(draw(settingsViewFixture, send), "form").find(
    (one) => one.attrs.id === "weave-add",
  );
  add?.on.submit?.(happening(fields));
  return sent;
};

test("WEAVE-settings: the weave form sends one add-weave intent with the token variable's name", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "loop";
    field(fields, "weave-name").value = "Design loop";
    field(fields, "weave-address").value = "http://127.0.0.1:7711";
    field(fields, "weave-token").value = "LOOP_TOKEN";
  });
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-weave",
        weave: {
          id: "loop",
          name: "Design loop",
          address: "http://127.0.0.1:7711",
          tokenEnv: "LOOP_TOKEN",
        },
      },
    },
  ]);
});

test("WEAVE-settings: the weave form with no token variable sends a weave that names none", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "open";
    field(fields, "weave-name").value = "Open";
    field(fields, "weave-address").value = "http://127.0.0.1:7713";
  });
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-weave",
        weave: { id: "open", name: "Open", address: "http://127.0.0.1:7713" },
      },
    },
  ]);
});

test("WEAVE-settings: the weave form with no address sends nothing", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "loop";
    field(fields, "weave-name").value = "Design loop";
  });
  assert.deepEqual(sent, []);
});

test("WEAVE-token: the token field's label says it takes a variable's name and never the token", () => {
  const root = draw(settingsViewFixture);
  const label = byTag(root, "label").find((one) => one.attrs.for === "weave-token");
  assert.ok(label);
  assert.equal(
    textOf(label),
    "Name of the environment variable that holds the token, never the token itself",
  );
});

test("WEAVE-settings: a weave's test button sends the test", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const testButton = byTag(root, "button").find((one) => one.attrs.id === "weave-test-loop");
  assert.ok(testButton);
  click(testButton);
  assert.deepEqual(sent, [{ kind: "settings", op: { kind: "test-weave", id: "loop" } }]);
});

test("WEAVE-settings: a weave's remove button sends the removal", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const remove = byTag(root, "button").find((one) => one.attrs.id === "weave-remove-loop");
  assert.ok(remove);
  click(remove);
  assert.deepEqual(sent, [{ kind: "settings", op: { kind: "remove-weave", id: "loop" } }]);
});

test("WEAVE-settings: a weave's row shows its name, id, address, token variable, and last test", () => {
  assert.deepEqual(texts(weaveItem("weave-loop")), [
    "Design loop",
    "loop",
    "http://127.0.0.1:7711",
    "Token variable: LOOP_TOKEN",
    "Last test: design-loop is running: build b1, weavecode 0.1",
    "Test the weave Design loop",
    "Remove the weave Design loop",
  ]);
});

test("WEAVE-settings: a weave that names no token variable says so, and a failed test stands out", () => {
  const item = weaveItem("weave-angles");
  const failedTest = byTag(item, "p").find((one) => one.attrs.class === "why");
  assert.ok(failedTest);
  assert.equal(textOf(failedTest), "Last test: Unreachable: no answer at the address");
  assert.ok(texts(item).includes("Asks no token"));
});

test("WEAVE-settings: a settings view with no weave says there is none yet", () => {
  const root = draw({ ...settingsViewFixture, weaves: [] });
  assert.ok(texts(root).includes("No weave yet. Add one above."));
});

test("WEAVE-settings: a weave that was not tested shows no last test", () => {
  const untested = { id: "new", name: "New", address: "http://127.0.0.1:7714" };
  const root = draw({ ...settingsViewFixture, weaves: [untested] });
  assert.deepEqual(
    texts(root).filter((text) => text.startsWith("Last test:")),
    [],
  );
});
