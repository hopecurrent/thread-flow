// SPDX-License-Identifier: LicenseRef-Proprietary
// The Settings screen: adding a provider, cloning a character, testing a
// provider, assigning a role, and adding, testing, and removing a mailbox or
// a weave (`WEAVE-settings`), adding and removing a folder (`SET-intent`,
// `SET-view`), and setting a folder's gate and scripts (`FOLD-scripts`), each
// one intent.
import assert from "node:assert/strict";
import { Window } from "happy-dom";
import { test } from "vitest";
import { mount } from "../src/h.ts";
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
    "Open the weave Design loop",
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

test("WEAVE-env: the weave form sends its filled setting rows in order, a secret by its variable", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "loop";
    field(fields, "weave-name").value = "Design loop";
    field(fields, "weave-address").value = "http://127.0.0.1:7711";
    field(fields, "weave-setting-name-1").value = "MODEL";
    field(fields, "weave-setting-value-1").value = "small";
    field(fields, "weave-setting-name-3").value = "SERVICE_KEY";
    field(fields, "weave-setting-kind-3").value = "secret";
    field(fields, "weave-setting-value-3").value = "SERVICE_API_KEY";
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
          settings: [
            { kind: "typed", name: "MODEL", value: "small" },
            { kind: "secret", name: "SERVICE_KEY", variable: "SERVICE_API_KEY" },
          ],
        },
      },
    },
  ]);
});

test("WEAVE-validate: a setting row the service would refuse is sent as typed, for the service to say why", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "loop";
    field(fields, "weave-name").value = "Design loop";
    field(fields, "weave-address").value = "http://127.0.0.1:7711";
    field(fields, "weave-setting-value-2").value = "no name";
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
          settings: [{ kind: "typed", name: "", value: "no name" }],
        },
      },
    },
  ]);
});

test("WEAVE-env: each setting row's fields are labelled, and its value field says a secret is named, never given", () => {
  const root = draw(settingsViewFixture);
  const label = (id: string) => {
    const found = byTag(root, "label").find((one) => one.attrs.for === id);
    assert.ok(found, id);
    return textOf(found);
  };
  assert.equal(label("weave-setting-name-2"), "Setting 2: name of the variable its process gets");
  assert.equal(label("weave-setting-kind-2"), "Setting 2: where its value comes from");
  assert.match(label("weave-setting-value-2"), /never the secret itself/);
});

test("WEAVE-token: a weave's row lists its settings, a secret as its variable and never a value", () => {
  assert.deepEqual(texts(weaveItem("weave-press")).slice(5, 11), [
    "Settings its process is given",
    "MODEL",
    "small",
    "SERVICE_KEY",
    "secret: SERVICE_API_KEY",
    "Open the weave The press",
  ]);
});

test("WEAVE-env: a setting of a kind the screen does not know shows its name alone", () => {
  const press = settingsViewFixture.weaves.find((one) => one.id === "press");
  assert.ok(press);
  const later = { kind: "local-model-name", name: "MODEL_NAME" } as unknown as NonNullable<
    typeof press.settings
  >[number];
  const root = draw({
    ...settingsViewFixture,
    weaves: [{ ...press, settings: [later] }],
  });
  const list = byTag(root, "ul").find(
    (one) => one.attrs["aria-label"] === "Settings its process is given",
  );
  assert.ok(list);
  assert.deepEqual(texts(list).slice(1), ["MODEL_NAME"]);
});

test("WEAVE-start-env-model: the weave form sends a model kind as its word and a name, with no value", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "loop";
    field(fields, "weave-name").value = "Design loop";
    field(fields, "weave-address").value = "http://127.0.0.1:7711";
    field(fields, "weave-setting-name-1").value = "BASE_URL";
    field(fields, "weave-setting-kind-1").value = "model_address";
    field(fields, "weave-setting-value-1").value = "left behind";
    field(fields, "weave-setting-name-2").value = "MODEL";
    field(fields, "weave-setting-kind-2").value = "model_name";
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
          settings: [
            { kind: "model_address", name: "BASE_URL" },
            { kind: "model_name", name: "MODEL" },
          ],
        },
      },
    },
  ]);
});

test("WEAVE-start-env-model: a setting's kind choice offers the app's model in plain words", () => {
  const root = draw(settingsViewFixture);
  const choice = byTag(root, "select").find((one) => one.attrs.id === "weave-setting-kind-1");
  assert.ok(choice);
  assert.deepEqual(
    byTag(choice, "option").map((one) => [one.attrs.value, textOf(one)]),
    [
      ["typed", "Typed here"],
      ["secret", "A secret"],
      ["model_address", "The address of the model this app uses"],
      ["model_name", "Its model name"],
    ],
  );
});

test("WEAVE-start-env-model: choosing a model kind hides the row's value field, and typed shows it again", () => {
  const window = new Window();
  const parent = window.document.body as unknown as HTMLElement;
  mount(draw(settingsViewFixture), parent, window.document as unknown as Document);
  const kind = parent.querySelector<HTMLSelectElement>("#weave-setting-kind-2")!;
  const value = parent.querySelector<HTMLElement>("#weave-setting-value-field-2")!;
  const choose = (to: string) => {
    kind.value = to;
    kind.dispatchEvent(new window.Event("change") as unknown as Event);
  };
  assert.equal(value.hidden, false);
  choose("model_name");
  assert.equal(value.hidden, true);
  choose("typed");
  assert.equal(value.hidden, false);
  choose("model_address");
  assert.equal(value.hidden, true);
});

test("WEAVE-start-env-model: a weave's row shows a model kind by its plain words", () => {
  const press = settingsViewFixture.weaves.find((one) => one.id === "press");
  assert.ok(press);
  const root = draw({
    ...settingsViewFixture,
    weaves: [
      {
        ...press,
        settings: [
          { kind: "model_address", name: "BASE_URL" },
          { kind: "model_name", name: "MODEL" },
        ],
      },
    ],
  });
  const list = byTag(root, "ul").find(
    (one) => one.attrs["aria-label"] === "Settings its process is given",
  );
  assert.ok(list);
  assert.deepEqual(texts(list).slice(1), [
    "BASE_URL",
    "the address of the model this app uses",
    "MODEL",
    "its model name",
  ]);
});

const folderItem = (id: string) => {
  const found = byTag(draw(settingsViewFixture), "li").find((one) => one.attrs.id === id);
  assert.ok(found, id);
  return found;
};

const sentByTheFolderForm = (fill: (fields: ReturnType<typeof form>) => void) => {
  const { sent, send } = recorder();
  const fields = form("folder-add", send);
  fill(fields);
  const add = byTag(draw(settingsViewFixture, send), "form").find(
    (one) => one.attrs.id === "folder-add",
  );
  add?.on.submit?.(happening(fields));
  return sent;
};

test("SET-intent: the folder form sends one add-folder intent with the gate as its words", () => {
  const sent = sentByTheFolderForm((fields) => {
    field(fields, "folder-id").value = "weaves";
    field(fields, "folder-name").value = "Weaves";
    field(fields, "folder-path").value = "/srv/weaves";
    field(fields, "folder-branch").value = "main";
    field(fields, "folder-gate").value = "stol  test";
    field(fields, "folder-places").value = "/srv/places";
  });
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-folder",
        folder: {
          id: "weaves",
          name: "Weaves",
          path: "/srv/weaves",
          branch: "main",
          gate: ["stol", "test"],
          placeRoot: "/srv/places",
        },
      },
    },
  ]);
});

test("SET-intent: the folder form with no place root sends a folder that names none", () => {
  const sent = sentByTheFolderForm((fields) => {
    field(fields, "folder-id").value = "notes";
    field(fields, "folder-name").value = "Notes";
    field(fields, "folder-path").value = "/srv/notes";
    field(fields, "folder-branch").value = "trunk";
    field(fields, "folder-gate").value = "true";
  });
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-folder",
        folder: { id: "notes", name: "Notes", path: "/srv/notes", branch: "trunk", gate: ["true"] },
      },
    },
  ]);
});

test("FOLD-validate: an unfinished folder form is sent, and the core says what is missing", () => {
  const sent = sentByTheFolderForm((fields) => {
    field(fields, "folder-id").value = "notes";
    field(fields, "folder-name").value = "Notes";
    field(fields, "folder-path").value = "/srv/notes";
  });
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-folder",
        folder: { id: "notes", name: "Notes", path: "/srv/notes", branch: "", gate: [] },
      },
    },
  ]);
});

test("SET-intent: a folder's remove button sends the removal", () => {
  const { sent, send } = recorder();
  const root = draw(settingsViewFixture, send);
  const remove = byTag(root, "button").find((one) => one.attrs.id === "folder-remove-weaves");
  assert.ok(remove);
  click(remove);
  assert.deepEqual(sent, [{ kind: "settings", op: { kind: "remove-folder", id: "weaves" } }]);
});

test("SET-view: a folder's row shows its name, id, path, branch, gate, scripts, and place root", () => {
  assert.deepEqual(texts(folderItem("folder-weaves")).slice(0, 7), [
    "Weaves",
    "weaves",
    "/srv/weaves",
    "Branch: main",
    "Gate: stol test",
    "Scripts: check, test",
    "Cards' places: /srv/places",
  ]);
});

test("FOLD-scripts: a folder with no script says so", () => {
  assert.ok(texts(folderItem("folder-notes")).includes("No script"));
});

const sentByTheScriptsForm = (id: string, fill: (fields: ReturnType<typeof form>) => void) => {
  const { sent, send } = recorder();
  const fields = form(`folder-scripts-${id}`, send);
  fill(fields);
  const set = byTag(draw(settingsViewFixture, send), "form").find(
    (one) => one.attrs.id === `folder-scripts-${id}`,
  );
  set?.on.submit?.(happening(fields));
  return sent;
};

const setScripts = (id: string, gate: string[], scripts: [string, string[]][]) => [
  {
    kind: "settings",
    op: {
      kind: "set-folder-scripts",
      id,
      gate,
      scripts: scripts.map(([name, words]) => ({ name, kind: "local", words })),
    },
  },
];

test("FOLD-scripts: the scripts form starts with the folder's gate and scripts and one empty pair", () => {
  const fields = form("folder-scripts-weaves", recorder().send);
  assert.deepEqual(
    fields.elements.map((one) => [one.name, one.value]),
    [
      ["gate", "stol test"],
      ["script_name", "check"],
      ["script_command", "stol check"],
      ["script_name", "test"],
      ["script_command", "stol test"],
      ["script_name", ""],
      ["script_command", ""],
    ],
  );
});

test("FOLD-scripts: the scripts form sent as it stands sends the folder's gate and scripts", () => {
  const sent = sentByTheScriptsForm("weaves", () => undefined);
  assert.deepEqual(
    sent,
    setScripts(
      "weaves",
      ["stol", "test"],
      [
        ["check", ["stol", "check"]],
        ["test", ["stol", "test"]],
      ],
    ),
  );
});

test("FOLD-scripts: the scripts form sends a new script and a new gate as their words", () => {
  const sent = sentByTheScriptsForm("notes", (fields) => {
    field(fields, "folder-gate-notes").value = "stol  test --all";
    field(fields, "folder-script-name-notes-0").value = "check";
    field(fields, "folder-script-command-notes-0").value = "stol check";
  });
  assert.deepEqual(
    sent,
    setScripts("notes", ["stol", "test", "--all"], [["check", ["stol", "check"]]]),
  );
});

test("FOLD-scripts: a script whose name and command are both cleared is left out", () => {
  const sent = sentByTheScriptsForm("weaves", (fields) => {
    field(fields, "folder-script-name-weaves-0").value = "";
    field(fields, "folder-script-command-weaves-0").value = "";
  });
  assert.deepEqual(sent, setScripts("weaves", ["stol", "test"], [["test", ["stol", "test"]]]));
});

test("TASK-scripts: a script with a name and no command is sent for the core to refuse in words", () => {
  const sent = sentByTheScriptsForm("notes", (fields) => {
    field(fields, "folder-script-name-notes-0").value = "check";
  });
  assert.deepEqual(sent, setScripts("notes", ["true"], [["check", []]]));
});

test("FOLD-validate: the scripts form with no gate is sent, and the core says what is missing", () => {
  const sent = sentByTheScriptsForm("weaves", (fields) => {
    field(fields, "folder-gate-weaves").value = " ";
  });
  const scripts: [string, string[]][] = [
    ["check", ["stol", "check"]],
    ["test", ["stol", "test"]],
  ];
  assert.deepEqual(sent, setScripts("weaves", [], scripts));
});

test("FOLD-body: a folder with no place root says where its cards' places are", () => {
  assert.ok(texts(folderItem("folder-notes")).includes("Cards' places: in Thread Flow's own data"));
});

test("SET-view: a settings view with no folder says there is none yet", () => {
  const root = draw({ ...settingsViewFixture, folders: [] });
  assert.ok(texts(root).includes("No folder yet. Add one above."));
});

// ---------------------------------------------- a weave Thread Flow runs

test("WEAVE-runs: the weave form with a file and a port sends a weave Thread Flow runs, with no address needed", () => {
  const sent = sentByTheWeaveForm((fields) => {
    field(fields, "weave-id").value = "mill";
    field(fields, "weave-name").value = "The mill";
    field(fields, "weave-file").value = "/srv/weaves/mill.stol.json";
    field(fields, "weave-port").value = "7714";
  });
  assert.deepEqual(sent, [
    {
      kind: "settings",
      op: {
        kind: "add-weave",
        weave: {
          id: "mill",
          name: "The mill",
          address: "",
          runs: { file: "/srv/weaves/mill.stol.json", port: 7714 },
        },
      },
    },
  ]);
});

test.each([
  ["a file and no port", "/srv/weaves/mill.stol.json", "", "weave-port"],
  ["a port and no file", "", "7714", "weave-file"],
  ["a port that is not a number", "/srv/weaves/mill.stol.json", "http", "weave-port"],
  ["port 0", "/srv/weaves/mill.stol.json", "0", "weave-port"],
  ["a port over 65535", "/srv/weaves/mill.stol.json", "65536", "weave-port"],
])(
  "WEAVE-runs: the weave form with %s sends nothing, and the field to fill takes the focus",
  (_what, file, port, focused) => {
    const { sent, send } = recorder();
    const fields = form("weave-add", send);
    field(fields, "weave-id").value = "mill";
    field(fields, "weave-name").value = "The mill";
    field(fields, "weave-file").value = file;
    field(fields, "weave-port").value = port;
    const add = byTag(draw(settingsViewFixture, send), "form").find(
      (one) => one.attrs.id === "weave-add",
    );
    add?.on.submit?.(happening(fields));
    assert.deepEqual([sent, field(fields, focused).focused], [[], 1]);
  },
);

test("WEAVE-runs: the weave form says in plain words that filling the file and the port means Thread Flow runs the weave", () => {
  const root = draw(settingsViewFixture);
  const add = byTag(root, "form").find((one) => one.attrs.id === "weave-add")!;
  const labels = byTag(add, "label").map((one) => [one.attrs.for, textOf(one)]);
  assert.deepEqual(
    labels.filter(([id]) => id === "weave-file" || id === "weave-port"),
    [
      ["weave-file", "The weave's file on this device"],
      ["weave-port", "Port"],
    ],
  );
  assert.ok(
    texts(add).includes(
      "Fill in the file and the port and Thread Flow runs the weave itself, at that port on this device. The address is then not needed.",
    ),
  );
});

test("WEAVE-runs: the row of a weave Thread Flow runs says so, with its file and its port", () => {
  assert.ok(
    texts(weaveItem("weave-press")).includes(
      "Thread Flow runs it, from /srv/weaves/press.stol.json at port 7715",
    ),
  );
});

test("WEAVE-runs: the row of a weave somebody else started does not say Thread Flow runs it", () => {
  assert.equal(
    texts(weaveItem("weave-loop")).some((one) => one.startsWith("Thread Flow runs it")),
    false,
  );
});

test("WEAVE-runs-fault: the row of a weave that did not start shows why, as plain text", () => {
  const item = weaveItem("weave-mill");
  const why = byTag(item, "p").find((one) => one.attrs.class === "why");
  assert.equal(
    why && textOf(why),
    "the weave mill did not start: no stol binary is at /srv/data/stol/v0.1.0/stol; cargo xtask stol fetches it",
  );
});

test("WEAVE-runs-fault: the row of a weave that started shows no fault", () => {
  const item = weaveItem("weave-press");
  assert.equal(
    byTag(item, "p").some((one) => one.attrs.class === "why"),
    false,
  );
});
