// SPDX-License-Identifier: LicenseRef-Proprietary
// The Settings screen: providers, character templates, the person's
// characters, and the roles they fill. Every change is one settings intent;
// the core answers with the whole screen again.
import type { CharacterRow } from "../../../generated/CharacterRow.ts";
import type { ProviderRow } from "../../../generated/ProviderRow.ts";
import type { RoleName } from "../../../generated/RoleName.ts";
import type { SettingsView } from "../../../generated/SettingsView.ts";
import { named, type Fields } from "../form.ts";
import { h, type Handler, type VNode } from "../h.ts";
import { fill, S } from "../strings.ts";
import type { Send } from "./send.ts";

const ROLES: RoleName[] = ["card-maker", "doer", "explainer"];

const line = (form: Fields, name: string): string => named(form, name)[0]?.value.trim() ?? "";
const tick = (form: Fields, name: string): boolean => named(form, name)[0]?.checked ?? false;
const words = (text: string): string[] =>
  text
    .split(",")
    .map((one) => one.trim())
    .filter((one) => one !== "");

function field(id: string, name: string, label: string): VNode {
  return h(
    "span",
    { class: "field" },
    h("label", { for: id }, label),
    h("input", { id, name, type: "text" }),
  );
}

function providerForm(send: Send): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const id = line(form, "id");
    const label = line(form, "label");
    const baseUrl = line(form, "base_url");
    if (!id || !label || !baseUrl) return;
    send({
      kind: "settings",
      op: {
        kind: "add-provider",
        profile: {
          id,
          label,
          baseUrl,
          keyEnv: words(line(form, "key_env")),
          baseEnv: words(line(form, "base_env")),
          models: words(line(form, "models")),
          hosted: tick(form, "hosted"),
          enabled: true,
        },
      },
    });
  };
  return h(
    "form",
    { id: "provider-add", class: "settings-form", novalidate: true, on: { submit } },
    h("h3", {}, S.settings.addProvider),
    h(
      "p",
      {},
      field("provider-id", "id", S.settings.id),
      field("provider-label", "label", S.settings.label),
      field("provider-url", "base_url", S.settings.baseUrl),
      field("provider-key", "key_env", S.settings.keyEnv),
      field("provider-base", "base_env", S.settings.baseEnv),
      field("provider-models", "models", S.settings.models),
    ),
    h(
      "p",
      { class: "buttons" },
      h(
        "label",
        { for: "provider-hosted" },
        h("input", { id: "provider-hosted", type: "checkbox", name: "hosted" }),
        S.settings.hosted,
      ),
      h("button", { type: "submit", id: "provider-add-send" }, S.settings.add),
    ),
  );
}

function providerRow(provider: ProviderRow, send: Send): VNode {
  const test: Handler = () =>
    send({ kind: "settings", op: { kind: "test-provider", id: provider.id } });
  const remove: Handler = () =>
    send({ kind: "settings", op: { kind: "remove-provider", id: provider.id } });
  const source = provider.source === "builtin" ? S.settings.source.builtin : S.settings.source.user;
  return h(
    "li",
    { id: `provider-${provider.id}` },
    h("strong", {}, provider.label),
    h("span", { class: "quiet" }, source),
    h("p", { class: "quiet" }, h("span", {}, provider.id), h("span", {}, provider.baseUrl)),
    provider.lastTest &&
      h(
        "p",
        { class: provider.lastTest.ok ? "quiet" : "why" },
        fill(S.settings.tested, { text: provider.lastTest.text }),
      ),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        { type: "button", id: `provider-test-${provider.id}`, on: { click: test } },
        S.settings.test,
      ),
      provider.source === "user" &&
        h(
          "button",
          {
            type: "button",
            id: `provider-remove-${provider.id}`,
            on: { click: remove },
          },
          S.settings.remove,
        ),
    ),
  );
}

function cloneForm(view: SettingsView, send: Send): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const id = line(form, "id");
    const name = line(form, "name");
    const template = line(form, "template");
    const provider = line(form, "provider");
    const model = line(form, "model");
    if (!id || !name || !template || !provider || !model) return;
    send({
      kind: "settings",
      op: { kind: "clone-character", template, id, name, provider, model },
    });
  };
  return h(
    "form",
    { id: "character-clone", class: "settings-form", novalidate: true, on: { submit } },
    h("h3", {}, S.settings.clone),
    h(
      "p",
      {},
      h(
        "span",
        { class: "field" },
        h("label", { for: "clone-template" }, S.settings.template),
        h(
          "select",
          { id: "clone-template", name: "template" },
          view.templates.map((one) => h("option", { value: one.id }, one.name)),
        ),
      ),
      h(
        "span",
        { class: "field" },
        h("label", { for: "clone-id" }, S.settings.id),
        h("input", { id: "clone-id", name: "id", type: "text" }),
      ),
      h(
        "span",
        { class: "field" },
        h("label", { for: "clone-name" }, S.settings.characterName),
        h("input", { id: "clone-name", name: "name", type: "text" }),
      ),
      h(
        "span",
        { class: "field" },
        h("label", { for: "clone-provider" }, S.settings.provider),
        h(
          "select",
          { id: "clone-provider", name: "provider" },
          view.providers
            .filter((one) => one.enabled)
            .map((one) => h("option", { value: one.id }, one.label)),
        ),
      ),
      h(
        "span",
        { class: "field" },
        h("label", { for: "clone-model" }, S.settings.model),
        h("input", { id: "clone-model", name: "model", type: "text" }),
      ),
    ),
    h(
      "p",
      { class: "buttons" },
      h("button", { type: "submit", id: "character-clone-send" }, S.settings.clone),
    ),
  );
}

function roleButton(character: CharacterRow, role: RoleName, send: Send): VNode {
  const assign: Handler = () =>
    send({
      kind: "settings",
      op: { kind: "assign-role", role, character: character.name },
    });
  return h(
    "button",
    {
      type: "button",
      id: `role-${role}-${character.id}`,
      on: { click: assign },
      "aria-pressed": character.roles.includes(role) ? "true" : "false",
    },
    S.settings.role[role],
  );
}

function characterRow(character: CharacterRow, send: Send): VNode {
  const remove: Handler = () =>
    send({ kind: "settings", op: { kind: "remove-character", id: character.id } });
  return h(
    "li",
    { id: `character-${character.id}` },
    h("strong", {}, character.name),
    !character.enabled && h("span", { class: "quiet" }, S.settings.disabled),
    h("p", { class: "quiet" }, h("span", {}, character.provider), h("span", {}, character.model)),
    h(
      "p",
      { class: "buttons" },
      ROLES.map((role) => roleButton(character, role, send)),
    ),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        {
          type: "button",
          id: `character-remove-${character.id}`,
          on: { click: remove },
        },
        S.settings.remove,
      ),
    ),
  );
}

/** The Settings screen. */
export function settings(view: SettingsView, send: Send): VNode {
  return h(
    "div",
    { class: "settings" },
    h("h1", {}, S.settings.heading),
    h(
      "section",
      {},
      h("h2", {}, S.settings.providers),
      providerForm(send),
      view.providers.length === 0
        ? h("p", { class: "quiet" }, S.settings.noProvider)
        : h(
            "ul",
            {},
            view.providers.map((one) => providerRow(one, send)),
          ),
    ),
    h(
      "section",
      {},
      h("h2", {}, S.settings.templates),
      view.templates.length === 0
        ? h("p", { class: "quiet" }, S.settings.noCharacter)
        : cloneForm(view, send),
    ),
    h(
      "section",
      {},
      h("h2", {}, S.settings.characters),
      view.characters.length === 0
        ? h("p", { class: "quiet" }, S.settings.noCharacter)
        : h(
            "ul",
            {},
            view.characters.map((one) => characterRow(one, send)),
          ),
    ),
    h(
      "section",
      {},
      h("h2", {}, S.settings.roles),
      h(
        "ul",
        {},
        view.roles.map((one) =>
          h("li", {}, h("span", {}, S.settings.role[one.role]), h("span", {}, one.character ?? "")),
        ),
      ),
    ),
  );
}
