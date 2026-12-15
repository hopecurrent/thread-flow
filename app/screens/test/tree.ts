// SPDX-License-Identifier: LicenseRef-Proprietary
// Reading a tree of virtual nodes as a person or a screen reader would, and
// pressing its controls, with no browser.
import type { Intent } from "../../generated/Intent.ts";
import type { Field, Fields } from "../src/form.ts";
import type { Happening, VNode } from "../src/h.ts";
import { card } from "../src/screens/card.ts";
import { help } from "../src/screens/help.ts";
import { inbox } from "../src/screens/inbox.ts";
import { thread } from "../src/screens/thread.ts";
import { list } from "../src/screens/list.ts";
import { newCard } from "../src/screens/new.ts";
import { roster } from "../src/screens/roster.ts";
import { settings } from "../src/screens/settings.ts";
import { status } from "../src/screens/status.ts";
import { weave } from "../src/screens/weave.ts";
import type { Send } from "../src/screens/send.ts";
import type { Screen } from "../src/transport.ts";

/** The node and every node under it, in the page's order. */
export function walk(node: VNode): VNode[] {
  return [
    node,
    ...node.children.flatMap((child) => (typeof child === "string" ? [] : walk(child))),
  ];
}

/** All the text under a node, joined. */
export function textOf(node: VNode): string {
  return node.children.map((child) => (typeof child === "string" ? child : textOf(child))).join("");
}

export const byTag = (root: VNode, ...tags: string[]): VNode[] =>
  walk(root).filter((node) => tags.includes(node.tag));

/** The attributes whose value a person reads or hears. */
export const READ_ATTRS = ["aria-label", "title", "placeholder", "alt"];

/** Every piece of text the tree puts on the page: each text child, each read attribute. */
export function texts(root: VNode): string[] {
  return walk(root).flatMap((node) => [
    ...node.children.filter((child) => typeof child === "string"),
    ...READ_ATTRS.map((name) => node.attrs[name]).filter((value) => typeof value === "string"),
  ]);
}

/** How many times a text stands on the page as a piece of its own. */
export const times = (root: VNode, text: string): number =>
  texts(root).filter((piece) => piece === text).length;

/** The accessible name: aria-label, else a field's label, else the node's own text. */
export function nameOf(root: VNode, node: VNode): string {
  const label = node.attrs["aria-label"];
  if (typeof label === "string") return label;
  if (node.tag === "input" || node.tag === "textarea" || node.tag === "select") {
    const forIt = byTag(root, "label").find((l) => l.attrs.for === node.attrs.id);
    return forIt ? textOf(forIt) : "";
  }
  return textOf(node);
}

/** The one control of a kind with an accessible name. */
export function control(root: VNode, tag: string, name: string): VNode {
  const found = byTag(root, tag).filter((node) => nameOf(root, node) === name);
  if (found.length !== 1) throw new Error(`${found.length} ${tag} named ${name}`);
  return found[0]!;
}

export const happening = (currentTarget: unknown = null): Happening & { prevented: boolean } => ({
  prevented: false,
  currentTarget,
  preventDefault() {
    this.prevented = true;
  },
});

/** Presses a button. */
export function click(node: VNode): void {
  node.on.click?.(happening());
}

export type FakeField = Field & { value: string; checked: boolean; focused: number; id: string };

/** A form or fieldset standing in for the real one, with the fields the tree gives it. */
export function fieldsOf(node: VNode): Fields & { elements: FakeField[] } {
  const chosen = (select: VNode): string => {
    const options = byTag(select, "option");
    const picked = options.find((option) => option.attrs.selected === true) ?? options[0];
    return typeof picked?.attrs.value === "string" ? picked.attrs.value : "";
  };
  const elements = byTag(node, "input", "textarea", "select").map((field): FakeField => ({
    id: String(field.attrs.id),
    name: String(field.attrs.name),
    value:
      field.tag === "select"
        ? chosen(field)
        : typeof field.attrs.value === "string"
          ? field.attrs.value
          : "",
    checked: field.attrs.checked === true,
    disabled: false,
    focused: 0,
    focus() {
      this.focused += 1;
    },
  }));
  const request = node.attrs["data-request"];
  return { elements, dataset: typeof request === "string" ? { request } : {} };
}

export const field = (fields: { elements: FakeField[] }, id: string): FakeField => {
  const found = fields.elements.find((f) => f.id === id);
  if (!found) throw new Error(id);
  return found;
};

/** A `send` that records. */
export function recorder(): { sent: Intent[]; send: Send } {
  const sent: Intent[] = [];
  return { sent, send: (intent) => sent.push(intent) };
}

/** The request key the tests draw the new-card form with. */
export const REQUEST = "request-key-1";

/** Any recorded view, drawn. */
export function draw(
  view: Screen,
  send: Send = () => {},
  sendKey: SendKey = () => {},
): VNode {
  switch (view.kind) {
    case "list":
      return list(view);
    case "card":
      return card(view, send, REQUEST);
    case "new":
      return newCard(view, send, REQUEST);
    case "help":
      return help(view);
    case "settings":
      return settings(view, send, sendKey);
    case "roster":
      return roster(view);
    case "inbox":
      return inbox(view);
    case "thread":
      return thread(view, send, REQUEST);
    case "weave":
      return weave(view);
    case "status":
      return status(view);
  }
}
