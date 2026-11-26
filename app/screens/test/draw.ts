// SPDX-License-Identifier: LicenseRef-Proprietary
// A view drawn into a DOM, as the HTML the tests keep: one tag on each line,
// so a diff reads by element.
import { Window } from "happy-dom";
import { mount } from "../src/h.ts";
import type { Screen } from "../src/transport.ts";
import { draw } from "./tree.ts";

/** The HTML a view draws. */
export function rendered(view: Screen): string {
  const window = new Window();
  const parent = window.document.body as unknown as HTMLElement;
  mount(draw(view), parent, window.document as unknown as Document);
  return `${parent.innerHTML.replace(/></g, ">\n<")}\n`;
}
