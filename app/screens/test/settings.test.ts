// SPDX-License-Identifier: LicenseRef-Proprietary
// The Settings screen: adding a provider, cloning a character, testing a
// provider, and assigning a role, each one intent.
import assert from "node:assert/strict";
import { test } from "vitest";
import { byTag, click, field, fieldsOf, happening, recorder } from "./tree.ts";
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
