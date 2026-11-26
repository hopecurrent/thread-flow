// SPDX-License-Identifier: LicenseRef-Proprietary
// The virtual node, and mount against a stand-in for the page: just enough of
// an element and a document for mount to build into.
import assert from "node:assert/strict";
import { test } from "vitest";
import { h, mount, type Handler, type VNode } from "../src/h.ts";

test("h makes a plain node of a tag, its attributes and its children", () => {
  assert.deepEqual(h("a", { href: "#list" }, "Cards"), {
    tag: "a",
    attrs: { href: "#list" },
    on: {},
    children: ["Cards"],
  });
});

test("h keeps handlers under on, apart from the attributes", () => {
  const click: Handler = () => {};
  const node = h("button", { type: "button", on: { click } });
  assert.deepEqual(node.attrs, { type: "button" });
  assert.equal(node.on.click, click);
});

test("h leaves out an attribute that is false or missing, and keeps one that is true", () => {
  assert.deepEqual(h("input", { checked: true, disabled: false, name: undefined }).attrs, {
    checked: true,
  });
});

test("h leaves out a child that is false or missing, and keeps an empty text", () => {
  assert.deepEqual(h("p", {}, "a", false, null, undefined, "", h("b")).children, ["a", "", h("b")]);
});

test("h flattens a list of children", () => {
  assert.deepEqual(h("ul", {}, [h("li"), false, h("li")], "x").children, [h("li"), h("li"), "x"]);
});

test("h with a tag alone has no attributes, handlers or children", () => {
  assert.deepEqual(h("br"), { tag: "br", attrs: {}, on: {}, children: [] });
});

class FakeElement {
  readonly tagName: string;
  readonly attrs = new Map<string, string>();
  readonly listeners = new Map<string, Handler>();
  readonly dataset: Record<string, string | undefined> = {};
  children: (FakeElement | string)[] = [];
  id = "";
  value = "";
  checked = false;
  disabled = false;
  readonly page: FakeDocument;
  constructor(tag: string, page: FakeDocument) {
    this.tagName = tag.toUpperCase();
    this.page = page;
  }
  setAttribute(name: string, value: string): void {
    this.attrs.set(name, value);
    if (name === "id") this.id = value;
    if (name === "checked") this.checked = true;
    if (name === "data-request") this.dataset.request = value;
  }
  addEventListener(type: string, handler: Handler): void {
    this.listeners.set(type, handler);
  }
  append(...children: (FakeElement | string)[]): void {
    this.children.push(...children);
  }
  replaceChildren(...children: (FakeElement | string)[]): void {
    this.children = children;
  }
  querySelectorAll(selector: string): FakeElement[] {
    assert.equal(selector, "[id]");
    return this.children.flatMap((child) =>
      typeof child === "string"
        ? []
        : [...(child.id === "" ? [] : [child]), ...child.querySelectorAll(selector)],
    );
  }
  focus(): void {
    this.page.activeElement = this;
  }
  get type(): string {
    return this.attrs.get("type") ?? "text";
  }
  get(id: string): FakeElement {
    const found = this.querySelectorAll("[id]").find((element) => element.id === id);
    assert.ok(found, id);
    return found;
  }
}

class FakeDocument {
  activeElement: FakeElement | null = null;
  createElement(tag: string): FakeElement {
    return new FakeElement(tag, this);
  }
}

function page() {
  const document = new FakeDocument();
  const parent = new FakeElement("main", document);
  const draw = (node: VNode) =>
    mount(node, parent as unknown as HTMLElement, document as unknown as Document);
  return { document, parent, draw };
}

const form = (key: string, ...more: VNode[]): VNode =>
  h(
    "form",
    { id: "new-card", "data-request": key },
    h("textarea", { id: "what" }),
    h("input", { id: "doer-person", type: "radio", checked: true }),
    h("input", { id: "doer-character", type: "radio" }),
    h("input", { id: "waits-8", type: "checkbox" }),
    ...more,
  );

test("mount builds elements with their attributes, text and children", () => {
  const { parent, draw } = page();
  draw(h("p", { class: "quiet", hidden: true }, "one ", h("b", {}, "two")));
  assert.equal(parent.children.length, 1);
  const p = parent.children[0] as FakeElement;
  assert.equal(p.tagName, "P");
  assert.deepEqual(
    [...p.attrs],
    [
      ["class", "quiet"],
      ["hidden", ""],
    ],
  );
  assert.equal(p.children[0], "one ");
  assert.deepEqual((p.children[1] as FakeElement).children, ["two"]);
});

test("mount listens with each handler", () => {
  const { parent, draw } = page();
  const click: Handler = () => {};
  draw(h("button", { id: "stop", on: { click } }));
  assert.equal(parent.get("stop").listeners.get("click"), click);
});

test("mount replaces what the parent held", () => {
  const { parent, draw } = page();
  draw(h("p", { id: "first" }));
  draw(h("p", { id: "second" }));
  assert.deepEqual(
    parent.querySelectorAll("[id]").map((element) => element.id),
    ["second"],
  );
});

test("a view drawn again keeps the text the person has typed", () => {
  const { parent, draw } = page();
  draw(form("key-1"));
  parent.get("what").value = "Order the flo";
  draw(form("key-2"));
  assert.equal(parent.get("what").value, "Order the flo");
});

test("a view drawn again keeps the text typed in a line", () => {
  const { parent, draw } = page();
  const line = h("input", { id: "what", type: "text" });
  draw(line);
  parent.get("what").value = "Order the flo";
  draw(line);
  assert.equal(parent.get("what").value, "Order the flo");
});

test("a view drawn again keeps the choices the person has made", () => {
  const { parent, draw } = page();
  draw(form("key-1"));
  parent.get("doer-person").checked = false;
  parent.get("doer-character").checked = true;
  parent.get("waits-8").checked = true;
  parent.get("waits-8").disabled = true;
  draw(form("key-2"));
  assert.equal(parent.get("doer-person").checked, false);
  assert.equal(parent.get("doer-character").checked, true);
  assert.equal(parent.get("waits-8").checked, true);
  assert.equal(parent.get("waits-8").disabled, true);
});

test("a form drawn again keeps its first request key", () => {
  const { parent, draw } = page();
  draw(form("key-1"));
  draw(form("key-2"));
  assert.equal(parent.get("new-card").dataset.request, "key-1");
});

test("a form drawn over another screen takes its new request key", () => {
  const { parent, draw } = page();
  draw(h("p", { id: "elsewhere" }));
  draw(form("key-2"));
  assert.equal(parent.get("new-card").dataset.request, "key-2");
});

test("a view drawn again keeps the focus on the control that had it", () => {
  const { document, parent, draw } = page();
  draw(h("ul", {}, h("a", { id: "card-5" }), h("a", { id: "card-8" })));
  parent.get("card-8").focus();
  draw(h("ul", {}, h("a", { id: "card-5" }), h("a", { id: "card-8" })));
  assert.equal(document.activeElement, parent.get("card-8"));
});

test("a field that is new to the screen starts as the view gives it", () => {
  const { parent, draw } = page();
  draw(form("key-1"));
  parent.get("what").value = "typed";
  draw(form("key-1", h("textarea", { id: "other" }), h("input", { id: "waits-9", checked: true })));
  assert.equal(parent.get("other").value, "");
  assert.equal(parent.get("waits-9").checked, true);
});

test("a button's state is not carried over", () => {
  const { parent, draw } = page();
  draw(h("button", { id: "stop" }));
  parent.get("stop").disabled = true;
  draw(h("button", { id: "stop" }));
  assert.equal(parent.get("stop").disabled, false);
});
