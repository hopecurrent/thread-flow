// SPDX-License-Identifier: LicenseRef-Proprietary
// The Settings screen: providers, character templates, the person's
// characters, the roles they fill, the mailboxes, the weaves
// (`WEAVE-settings`), and the folders (`SET-view`, `FOLD-body`). Every change
// is one settings intent; the core answers with the whole screen again.
import type { CharacterRow } from "../../../generated/CharacterRow.ts";
import type { FolderRow } from "../../../generated/FolderRow.ts";
import type { MailboxKind } from "../../../generated/MailboxKind.ts";
import type { MailboxRow } from "../../../generated/MailboxRow.ts";
import type { ProviderRow } from "../../../generated/ProviderRow.ts";
import type { RoleName } from "../../../generated/RoleName.ts";
import type { SettingsView } from "../../../generated/SettingsView.ts";
import type { WeaveRow } from "../../../generated/WeaveRow.ts";
import type { WeaveSettingRow } from "../../../generated/WeaveSettingRow.ts";
import { named, type Fields } from "../form.ts";
import { h, type Handler, type VNode } from "../h.ts";
import { toFragment } from "../route.ts";
import { fill, S } from "../strings.ts";
import type { Send } from "./send.ts";

const ROLES: RoleName[] = ["card-maker", "doer", "explainer", "dealer"];

const line = (form: Fields, name: string): string => named(form, name)[0]?.value.trim() ?? "";
const tick = (form: Fields, name: string): boolean => named(form, name)[0]?.checked ?? false;
const optional = (text: string): string | undefined => (text === "" ? undefined : text);
const words = (text: string): string[] =>
  text
    .split(",")
    .map((one) => one.trim())
    .filter((one) => one !== "");

// A command line as its words: the program, then its arguments.
const commandWords = (text: string): string[] => text.split(/\s+/).filter((one) => one !== "");

function field(id: string, name: string, label: string, value?: string): VNode {
  return h(
    "span",
    { class: "field" },
    h("label", { for: id }, label),
    h("input", { id, name, type: "text", ...(value === undefined ? {} : { value }) }),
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

function mailboxForm(send: Send): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const id = line(form, "id");
    const label = line(form, "label");
    const address = line(form, "address");
    const kind: MailboxKind = line(form, "kind") === "imap" ? "imap" : "maildir";
    if (!id || !label || !address) return;
    const path = optional(line(form, "path"));
    const host = optional(line(form, "host"));
    const port = optional(line(form, "port"));
    const user = optional(line(form, "user"));
    const keyEnv = optional(line(form, "key_env"));
    const folder = optional(line(form, "folder"));
    send({
      kind: "settings",
      op: {
        kind: "add-mailbox",
        mailbox: {
          id,
          label,
          address,
          kind,
          ...(path === undefined ? {} : { path }),
          ...(host === undefined ? {} : { host }),
          ...(port !== undefined && /^\d+$/.test(port) ? { port: Number(port) } : {}),
          ...(user === undefined ? {} : { user }),
          ...(keyEnv === undefined ? {} : { keyEnv }),
          ...(folder === undefined ? {} : { folder }),
          enabled: true,
        },
      },
    });
  };
  return h(
    "form",
    { id: "mailbox-add", class: "settings-form", novalidate: true, on: { submit } },
    h("h3", {}, S.settings.addMailbox),
    h(
      "p",
      {},
      h(
        "span",
        { class: "field" },
        h("label", { for: "mailbox-kind" }, S.settings.kind),
        h(
          "select",
          { id: "mailbox-kind", name: "kind" },
          h("option", { value: "maildir" }, S.settings.mailboxKind.maildir),
          h("option", { value: "imap" }, S.settings.mailboxKind.imap),
        ),
      ),
      field("mailbox-id", "id", S.settings.id),
      field("mailbox-label", "label", S.settings.label),
      field("mailbox-address", "address", S.settings.address),
      field("mailbox-path", "path", S.settings.path),
      field("mailbox-host", "host", S.settings.host),
      field("mailbox-port", "port", S.settings.port),
      field("mailbox-user", "user", S.settings.user),
      field("mailbox-key", "key_env", S.settings.keyEnv),
      field("mailbox-folder", "folder", S.settings.folder),
    ),
    h(
      "p",
      { class: "buttons" },
      h("button", { type: "submit", id: "mailbox-add-send" }, S.settings.addMailbox),
    ),
  );
}

function mailboxRow(mailbox: MailboxRow, send: Send): VNode {
  const test: Handler = () =>
    send({ kind: "settings", op: { kind: "test-mailbox", id: mailbox.id } });
  const remove: Handler = () =>
    send({ kind: "settings", op: { kind: "remove-mailbox", id: mailbox.id } });
  const where =
    mailbox.kind === "maildir"
      ? (mailbox.path ?? S.settings.mailboxKind.maildir)
      : `${mailbox.host ?? ""}:${mailbox.port ?? ""}`;
  return h(
    "li",
    { id: `mailbox-${mailbox.id}` },
    h("strong", {}, mailbox.label),
    h("span", { class: "quiet" }, mailbox.address),
    h("p", { class: "quiet" }, where),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        { type: "button", id: `mailbox-test-${mailbox.id}`, on: { click: test } },
        fill(S.settings.testMailbox, { name: mailbox.label }),
      ),
      h(
        "button",
        { type: "button", id: `mailbox-remove-${mailbox.id}`, on: { click: remove } },
        fill(S.settings.removeMailbox, { name: mailbox.label }),
      ),
    ),
  );
}

/** A port as a person writes it: 1 to 65535, in digits. */
const portOf = (text: string): number | undefined => {
  const port = /^\d{1,5}$/.test(text) ? Number(text) : 0;
  return port >= 1 && port <= 65535 ? port : undefined;
};

// How many setting rows the weave form offers. A weave is added with its
// settings, since there is no operation that changes a weave's settings in
// place; the service says what a setting may be (`WEAVE-validate`).
const WEAVE_SETTING_ROWS = 3;

// The kinds the program fills in from the model this app uses, which carry
// no value of their own (`WEAVE-start-env-model`).
type ModelKind = "model_address" | "model_name";
const isModelKind = (kind: string | undefined): kind is ModelKind =>
  kind === "model_address" || kind === "model_name";

// The settings the form's rows hold, in their order. A row with a name or a
// value is sent as it is, so the service, not the screen, says what is wrong
// with it; an empty row adds nothing.
function settingsOf(form: Fields): WeaveSettingRow[] {
  const names = named(form, "setting_name");
  const kinds = named(form, "setting_kind");
  const values = named(form, "setting_value");
  return names.flatMap((field, at): WeaveSettingRow[] => {
    const name = field.value.trim();
    const value = values[at]?.value.trim() ?? "";
    const kind = kinds[at]?.value;
    if (isModelKind(kind)) return name === "" ? [] : [{ kind, name }];
    if (name === "" && value === "") return [];
    return kind === "secret"
      ? [{ kind: "secret", name, variable: value }]
      : [{ kind: "typed", name, value }];
  });
}

// One row of the form: a setting's name, its kind, and its value or, for a
// secret, the variable that holds it, never the secret (`WEAVE-env`). A kind
// the program fills in from the app's model hides the value field, since it
// takes no value.
function settingRow(at: number): VNode {
  const n = at + 1;
  const kinds = S.settings.weaveSettingKinds;
  const valueField = `weave-setting-value-field-${n}`;
  const chosen: Handler = (event) => {
    const kind = event.currentTarget as { value: string; ownerDocument: Document };
    kind.ownerDocument
      .getElementById(valueField)
      ?.toggleAttribute("hidden", isModelKind(kind.value));
  };
  return h(
    "p",
    { class: "setting-row" },
    field(`weave-setting-name-${n}`, "setting_name", fill(S.settings.weaveSettingName, { n })),
    h(
      "span",
      { class: "field" },
      h("label", { for: `weave-setting-kind-${n}` }, fill(S.settings.weaveSettingKind, { n })),
      h(
        "select",
        { id: `weave-setting-kind-${n}`, name: "setting_kind", on: { change: chosen } },
        h("option", { value: "typed" }, kinds.typed),
        h("option", { value: "secret" }, kinds.secret),
        h("option", { value: "model_address" }, kinds.model_address),
        h("option", { value: "model_name" }, kinds.model_name),
      ),
    ),
    h(
      "span",
      { id: valueField },
      field(`weave-setting-value-${n}`, "setting_value", fill(S.settings.weaveSettingValue, { n })),
    ),
  );
}

// The form names the variable that holds a weave's token and never takes the
// token itself (`WEAVE-token`); a weave that asks no token leaves it empty.
// Filling in the file or the port means Thread Flow runs the weave: both are
// then needed, and the address is derived (`WEAVE-runs`).
function weaveForm(send: Send): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const id = line(form, "id");
    const name = line(form, "name");
    const address = line(form, "address");
    const file = line(form, "file");
    const port = line(form, "port");
    const runs = file !== "" || port !== "";
    if (!id || !name || (!runs && !address)) return;
    const at = portOf(port);
    if (runs && (!file || at === undefined)) {
      named(form, file ? "port" : "file")[0]?.focus();
      return;
    }
    const tokenEnv = optional(line(form, "token_env"));
    const settings = settingsOf(form);
    send({
      kind: "settings",
      op: {
        kind: "add-weave",
        weave: {
          id,
          name,
          address,
          ...(tokenEnv === undefined ? {} : { tokenEnv }),
          ...(at === undefined ? {} : { runs: { file, port: at } }),
          ...(settings.length === 0 ? {} : { settings }),
        },
      },
    });
  };
  return h(
    "form",
    { id: "weave-add", class: "settings-form", novalidate: true, on: { submit } },
    h("h3", {}, S.settings.addWeave),
    h(
      "p",
      {},
      field("weave-id", "id", S.settings.id),
      field("weave-name", "name", S.settings.label),
      field("weave-address", "address", S.settings.address),
      field("weave-token", "token_env", S.settings.weaveTokenEnv),
      field("weave-file", "file", S.settings.weaveFile),
      field("weave-port", "port", S.settings.weavePort),
    ),
    h("p", { class: "quiet" }, S.settings.weaveRunsRule),
    h(
      "fieldset",
      { id: "weave-settings" },
      h("legend", {}, S.settings.weaveSettings),
      Array.from({ length: WEAVE_SETTING_ROWS }, (_, at) => settingRow(at)),
      h("p", { class: "quiet" }, S.settings.weaveSettingsRule),
    ),
    h(
      "p",
      { class: "buttons" },
      h("button", { type: "submit", id: "weave-add-send" }, S.settings.addWeave),
    ),
  );
}

// A setting as its row shows it: its name, then its value, or for a secret
// the variable that holds it and never a value (`WEAVE-token`). A kind this
// screen does not know shows its name alone.
function settingShown(setting: WeaveSettingRow): VNode[] {
  const name = h("span", {}, setting.name);
  switch (setting.kind) {
    case "typed":
      return [name, h("span", {}, setting.value)];
    case "secret":
      return [name, h("span", {}, fill(S.settings.weaveSecret, { variable: setting.variable }))];
    case "model_address":
    case "model_name":
      return [name, h("span", {}, S.settings.weaveFromTheModel[setting.kind])];
    default:
      return [name];
  }
}

function weaveRow(weave: WeaveRow, send: Send): VNode {
  const test: Handler = () => send({ kind: "settings", op: { kind: "test-weave", id: weave.id } });
  const remove: Handler = () =>
    send({ kind: "settings", op: { kind: "remove-weave", id: weave.id } });
  const token =
    weave.tokenEnv === undefined
      ? S.settings.weaveNoToken
      : fill(S.settings.weaveToken, { name: weave.tokenEnv });
  return h(
    "li",
    { id: `weave-${weave.id}` },
    h("strong", {}, weave.name),
    h("span", { class: "quiet" }, weave.id),
    h("p", { class: "quiet" }, h("span", {}, weave.address), h("span", {}, token)),
    // A weave Thread Flow runs says so, and why it did not start when it did
    // not, as plain text (`WEAVE-runs`, `WEAVE-runs-fault`).
    weave.runs !== undefined &&
      h(
        "p",
        { class: "quiet" },
        fill(S.settings.weaveRuns, { file: weave.runs.file, port: weave.runs.port }),
      ),
    weave.fault !== undefined && h("p", { class: "why" }, weave.fault),
    (weave.settings ?? []).length > 0 &&
      h(
        "ul",
        { class: "quiet", "aria-label": S.settings.weaveSettings },
        (weave.settings ?? []).map((one) => h("li", {}, ...settingShown(one))),
      ),
    weave.lastTest &&
      h(
        "p",
        { class: weave.lastTest.ok ? "quiet" : "why" },
        fill(S.settings.tested, { text: weave.lastTest.text }),
      ),
    h(
      "p",
      {},
      h(
        "a",
        { id: `weave-open-${weave.id}`, href: toFragment({ kind: "weave", id: weave.id }) },
        fill(S.settings.openWeave, { name: weave.name }),
      ),
    ),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        { type: "button", id: `weave-test-${weave.id}`, on: { click: test } },
        fill(S.settings.testWeave, { name: weave.name }),
      ),
      h(
        "button",
        { type: "button", id: `weave-remove-${weave.id}`, on: { click: remove } },
        fill(S.settings.removeWeave, { name: weave.name }),
      ),
    ),
  );
}

// A folder is added with its gate: the command a card's work must pass
// before it lands (`FOLD-validate`). What is left out is the core's to
// refuse, in words the person sees.
function folderForm(send: Send): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const id = line(form, "id");
    const name = line(form, "name");
    const path = line(form, "path");
    const branch = line(form, "branch");
    const gate = commandWords(line(form, "gate"));
    const placeRoot = optional(line(form, "place_root"));
    send({
      kind: "settings",
      op: {
        kind: "add-folder",
        folder: { id, name, path, branch, gate, ...(placeRoot === undefined ? {} : { placeRoot }) },
      },
    });
  };
  return h(
    "form",
    { id: "folder-add", class: "settings-form", novalidate: true, on: { submit } },
    h("h3", {}, S.settings.addFolder),
    h(
      "p",
      {},
      field("folder-id", "id", S.settings.id),
      field("folder-name", "name", S.settings.label),
      field("folder-path", "path", S.settings.folderPath),
      field("folder-branch", "branch", S.settings.folderBranch),
      field("folder-gate", "gate", S.settings.folderGate),
      field("folder-places", "place_root", S.settings.folderPlaceRoot),
    ),
    h(
      "p",
      { class: "buttons" },
      h("button", { type: "submit", id: "folder-add-send" }, S.settings.addFolder),
    ),
  );
}

// A folder's gate and its local scripts, set together (`FOLD-scripts`): one
// name and one command line for each script, and one empty pair for a new
// one. A pair left wholly empty is no script; the core checks the rest and
// says in words what it refuses.
function folderScriptsForm(folder: FolderRow, send: Send): VNode {
  const submit: Handler = (event) => {
    event.preventDefault();
    const form = event.currentTarget as Fields;
    const gate = commandWords(line(form, "gate"));
    const commands = named(form, "script_command");
    const scripts = named(form, "script_name")
      .map((name, at) => ({
        name: name.value.trim(),
        kind: "local" as const,
        words: commandWords(commands[at]?.value ?? ""),
      }))
      .filter((one) => one.name !== "" || one.words.length > 0);
    send({ kind: "settings", op: { kind: "set-folder-scripts", id: folder.id, gate, scripts } });
  };
  const pair = (at: number, name: string, command: string): VNode =>
    h(
      "p",
      {},
      field(`folder-script-name-${folder.id}-${at}`, "script_name", S.settings.scriptName, name),
      field(
        `folder-script-command-${folder.id}-${at}`,
        "script_command",
        S.settings.scriptCommand,
        command,
      ),
    );
  return h(
    "form",
    {
      id: `folder-scripts-${folder.id}`,
      class: "settings-form",
      novalidate: true,
      on: { submit },
    },
    h(
      "p",
      {},
      field(`folder-gate-${folder.id}`, "gate", S.settings.folderGate, folder.gate.join(" ")),
    ),
    folder.scripts.map((one, at) => pair(at, one.name, one.words.join(" "))),
    pair(folder.scripts.length, "", ""),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        { type: "submit", id: `folder-scripts-send-${folder.id}` },
        fill(S.settings.setFolderScripts, { name: folder.name }),
      ),
    ),
  );
}

function folderRow(folder: FolderRow, send: Send): VNode {
  const remove: Handler = () =>
    send({ kind: "settings", op: { kind: "remove-folder", id: folder.id } });
  const places =
    folder.placeRoot === undefined
      ? S.settings.folderNoPlaces
      : fill(S.settings.folderPlaces, { path: folder.placeRoot });
  const scripts =
    folder.scripts.length === 0
      ? S.settings.folderNoScript
      : fill(S.settings.folderScripts, { names: folder.scripts.map((one) => one.name).join(", ") });
  return h(
    "li",
    { id: `folder-${folder.id}` },
    h("strong", {}, folder.name),
    h("span", { class: "quiet" }, folder.id),
    h(
      "p",
      { class: "quiet" },
      h("span", {}, folder.path),
      h("span", {}, fill(S.settings.folderOnBranch, { branch: folder.branch })),
    ),
    h("p", { class: "quiet" }, fill(S.settings.folderGateIs, { command: folder.gate.join(" ") })),
    h("p", { class: "quiet" }, scripts),
    h("p", { class: "quiet" }, places),
    folderScriptsForm(folder, send),
    h(
      "p",
      { class: "buttons" },
      h(
        "button",
        { type: "button", id: `folder-remove-${folder.id}`, on: { click: remove } },
        fill(S.settings.removeFolder, { name: folder.name }),
      ),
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
    h(
      "section",
      {},
      h("h2", {}, S.settings.mailboxes),
      mailboxForm(send),
      view.mailboxes.length === 0
        ? h("p", { class: "quiet" }, S.settings.noMailbox)
        : h(
            "ul",
            {},
            view.mailboxes.map((one) => mailboxRow(one, send)),
          ),
    ),
    h(
      "section",
      {},
      h("h2", {}, S.settings.weaves),
      weaveForm(send),
      view.weaves.length === 0
        ? h("p", { class: "quiet" }, S.settings.noWeave)
        : h(
            "ul",
            {},
            view.weaves.map((one) => weaveRow(one, send)),
          ),
    ),
    h(
      "section",
      {},
      h("h2", {}, S.settings.folders),
      folderForm(send),
      view.folders.length === 0
        ? h("p", { class: "quiet" }, S.settings.noFolder)
        : h(
            "ul",
            {},
            view.folders.map((one) => folderRow(one, send)),
          ),
    ),
  );
}
