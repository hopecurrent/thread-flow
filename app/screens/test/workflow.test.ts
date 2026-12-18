// SPDX-License-Identifier: LicenseRef-Proprietary
// Workflows driven the way a person drives them: the real hub, the real
// screens, and a DOM. Each control is found by its role and name, pressed,
// and the intent goes to the hub as a browser would send it. Nothing is
// drawn on a screen; the page is read and pressed in happy-dom.
import assert from "node:assert/strict";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fireEvent, within } from "@testing-library/dom";
import { afterEach, test } from "vitest";
import { S } from "../src/strings.ts";
import { HUB, tool, workflow, type Workflow } from "./workflow.ts";

/** The hub is built with the Rust workspace; the workflows need it. */
const built = existsSync(HUB);

let running: Workflow | null = null;

afterEach(async () => {
  await running?.close();
  running = null;
});

/** A page with the workflow's hub, closed when the test ends. */
async function open(options: Parameters<typeof workflow>[0]): Promise<Workflow> {
  running = await workflow(options);
  return running;
}

/** The one control of a kind with this name. */
const control = (app: Workflow, role: "button" | "link", name: string): HTMLElement =>
  within(app.main).getByRole(role, { name });

/** A field by its label. */
const field = (form: HTMLElement, label: string): HTMLElement => within(form).getByLabelText(label);

/** The form a button sends. */
const formOf = (button: HTMLElement): HTMLElement => {
  const form = button.closest("form");
  assert.ok(form !== null, "the button is in a form");
  return form;
};

/** A field read as the element the screen reads. */
const input = (element: HTMLElement): HTMLInputElement => element as HTMLInputElement;

/** A Maildir with one thread of two messages. */
function maildir(scratch: string): string {
  const folder = join(scratch, "maildir");
  const cur = join(folder, "cur");
  mkdirSync(cur, { recursive: true });
  writeFileSync(
    join(cur, "one"),
    [
      "From: Ada Lovelace <ada@example.com>",
      "To: Grace Hopper <grace@example.com>",
      "Subject: Launch checklist",
      "Date: Mon, 3 Jun 2024 09:00:00 +0000",
      "Message-ID: <one@example.com>",
      "",
      "The checklist is ready for the launch.",
      "",
    ].join("\n"),
  );
  writeFileSync(
    join(cur, "two"),
    [
      "From: Grace Hopper <grace@example.com>",
      "To: Ada Lovelace <ada@example.com>",
      "Subject: Re: Launch checklist",
      "Date: Mon, 3 Jun 2024 10:00:00 +0000",
      "Message-ID: <two@example.com>",
      "References: <one@example.com>",
      "",
      "I will take the first two lines.",
      "",
    ].join("\n"),
  );
  return folder;
}

test.skipIf(!built)(
  "a thread becomes a card the person adds",
  async () => {
    let folder = "";
    const app = await open({
      prepare: (scratch) => {
        folder = maildir(scratch);
      },
      replies: [
        tool("draft", {
          title: "Finish the launch checklist",
          brief: "Name the two lines and say who takes each.",
        }),
        tool("ready", {}),
      ],
    });

    // Settings: connect the Maildir as a mailbox.
    const settings = await app.go("#settings");
    assert.equal(settings.kind, "settings");
    const add = control(app, "button", S.settings.addMailbox);
    const form = formOf(add);
    input(field(form, S.settings.id)).value = "work";
    input(field(form, S.settings.label)).value = "Work";
    input(field(form, S.settings.address)).value = "ada@example.com";
    // Both "Folder" fields are in this form; the Maildir's is the first.
    const [path] = within(form).getAllByLabelText(S.settings.path);
    input(path!).value = folder;
    fireEvent.click(add);

    const saved = await app.until(
      (view) => view.kind === "settings" && view.mailboxes.some((one) => one.id === "work"),
    );
    assert.equal(saved.kind, "settings");
    assert.ok(within(app.main).getByText("Work"), "the mailbox is listed");

    // The Inbox: the thread the mailbox holds, newest first.
    const inbox = await app.go("#inbox");
    assert.equal(inbox.kind, "inbox");
    assert.equal(inbox.threads.length, 1);
    const link = control(app, "link", "Launch checklist");
    fireEvent.click(link);

    // The thread: both messages, oldest first.
    const thread = await app.until((view) => view.kind === "thread");
    assert.equal(thread.kind, "thread");
    assert.equal(thread.subject, "Launch checklist");
    assert.equal(thread.messages.length, 2);
    assert.ok(within(app.main).getByText("The checklist is ready for the launch."));

    // Make a card from the thread, and wait for the card maker's draft.
    fireEvent.click(control(app, "button", S.thread.makeCard));
    const card = await app.until(
      (view) => view.kind === "card" && view.draft !== undefined && view.draft.thinking === false,
    );
    assert.equal(card.kind, "card");
    assert.equal(card.what, "Finish the launch checklist");
    assert.equal(card.draft?.ready, true);

    // Who does it: the person, then add the card.
    fireEvent.click(control(app, "button", S.person));
    await app.until((view) => view.kind === "card" && view.draft?.picked !== undefined);
    fireEvent.click(control(app, "button", S.draft.add));
    const added = await app.until((view) => view.kind === "card" && view.state === "requested");
    assert.equal(added.kind, "card");
    assert.equal(added.doer.kind, "person");
    assert.ok(within(app.main).getByText(S.card.move.promise));
  },
  30_000,
);

test.skipIf(!built)(
  "a person's card goes from New to accepted",
  async () => {
    const app = await open({
      replies: [
        tool("draft", {
          title: "Write the practice note",
          brief: "One page on what the practice taught.",
        }),
        tool("ready", {}),
      ],
    });

    // New: say the work.
    const fresh = await app.go("#new");
    assert.equal(fresh.kind, "new");
    const what = input(within(app.main).getByLabelText(S.new.what));
    what.value = "Write a practice note";
    fireEvent.click(control(app, "button", S.new.send));

    // The draft card, once the card maker has said what it has.
    const draft = await app.until(
      (view) => view.kind === "card" && view.draft !== undefined && view.draft.thinking === false,
    );
    assert.equal(draft.kind, "card");
    assert.equal(draft.state, "draft");
    assert.equal(draft.what, "Write the practice note");
    // The model is on the device, so the program loaded it as it started.
    assert.equal(app.warmed(), 1);

    // The person takes it, and adds it.
    fireEvent.click(control(app, "button", S.person));
    await app.until((view) => view.kind === "card" && view.draft?.picked !== undefined);
    fireEvent.click(control(app, "button", S.draft.add));
    await app.until((view) => view.kind === "card" && view.state === "requested");

    // Promise it, report it done, and accept it.
    fireEvent.click(control(app, "button", S.card.move.promise));
    const promised = await app.until((view) => view.kind === "card" && view.state === "promised");
    assert.equal(promised.kind, "card");

    const report = formOf(control(app, "button", S.card.report.send));
    const result = field(report, S.card.report.label) as HTMLTextAreaElement;
    result.value = "The note is written and in the folder.";
    fireEvent.click(control(app, "button", S.card.report.send));
    const reported = await app.until(
      (view) => view.kind === "card" && view.state === "reported-done",
    );
    assert.equal(reported.kind, "card");

    fireEvent.click(control(app, "button", S.card.move.accept));
    const accepted = await app.until((view) => view.kind === "card" && view.state === "accepted");
    assert.equal(accepted.kind, "card");
  },
  30_000,
);
