// SPDX-License-Identifier: LicenseRef-Proprietary
// A tiny virtual node. A screen is a function from a view to a tree of these,
// so a test reads the tree with no browser; `mount` turns a tree into
// elements and is, with main.ts, the only code that touches the page.

/** What a handler is given: the part of a DOM event the screens use. */
export type Happening = { preventDefault(): void; readonly currentTarget: unknown };
export type Handler = (event: Happening) => void;
export type Handlers = Readonly<Record<string, Handler>>;

export type VNode = {
  readonly tag: string;
  readonly attrs: Readonly<Record<string, string | true>>;
  readonly on: Handlers;
  readonly children: readonly (VNode | string)[];
};

export type Child = VNode | string | null | undefined | false;

/** Attributes by name (`true` for one with no value), and handlers under `on`. */
export type Props = Readonly<Record<string, string | boolean | undefined | Handlers>>;

/** A node. A false or missing attribute or child is left out; a list of children is flattened. */
export function h(
  tag: string,
  props: Props = {},
  ...children: (Child | readonly Child[])[]
): VNode {
  const attrs: Record<string, string | true> = {};
  let on: Handlers = {};
  for (const [name, value] of Object.entries(props)) {
    if (typeof value === "object") on = value;
    else if (value !== undefined && value !== false) attrs[name] = value;
  }
  const kept = children.flat().filter((child) => typeof child === "string" || !!child);
  return { tag, attrs, on, children: kept };
}

function build(node: VNode | string, document: Document): Node | string {
  if (typeof node === "string") return node;
  const element = document.createElement(node.tag);
  for (const [name, value] of Object.entries(node.attrs)) {
    element.setAttribute(name, value === true ? "" : value);
  }
  for (const [type, handler] of Object.entries(node.on)) element.addEventListener(type, handler);
  element.append(...node.children.map((child) => build(child, document)));
  return element;
}

function withIds(parent: HTMLElement): Map<string, HTMLElement> {
  const found = new Map<string, HTMLElement>();
  for (const element of parent.querySelectorAll<HTMLElement>("[id]"))
    found.set(element.id, element);
  return found;
}

const isInput = (element: HTMLElement): element is HTMLInputElement => element.tagName === "INPUT";
const isTextArea = (element: HTMLElement): element is HTMLTextAreaElement =>
  element.tagName === "TEXTAREA";

/**
 * Replaces the parent's content with the node. A view arrives whenever the
 * core's truth changes, so what the person has typed and not yet sent is
 * carried over to the element with the same id: a line's or a field's text, a
 * box's tick, a form's request key, and the focus.
 */
export function mount(node: VNode, parent: HTMLElement, document: Document): void {
  const before = withIds(parent);
  const focused = document.activeElement?.id;
  parent.replaceChildren(build(node, document));
  for (const [id, now] of withIds(parent)) {
    const was = before.get(id);
    if (!was) continue;
    if (was.dataset.request !== undefined) now.dataset.request = was.dataset.request;
    if (isTextArea(was) && isTextArea(now)) now.value = was.value;
    if (isInput(was) && isInput(now)) {
      now.checked = was.checked;
      now.disabled = was.disabled;
      if (was.type === "text") now.value = was.value;
    }
    if (id === focused) now.focus();
  }
}
