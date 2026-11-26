// SPDX-License-Identifier: LicenseRef-Proprietary
import { expect, test } from "vitest";
import { within } from "@testing-library/dom";
import { Window } from "happy-dom";
import { mount } from "../src/h.ts";
import { card } from "../src/screens/card.ts";
import { cardPerson } from "./views.ts";
import { REQUEST } from "./tree.ts";

// A mounted view read back the way a person's assistive software reads it, by
// query, not by the shape of the tree the screen returns. The DOM is built
// here so the other tests keep Node's own files and URLs.
test("a mounted card shows the work by its text", () => {
  const window = new Window();
  const parent = window.document.body as unknown as HTMLElement;
  mount(
    card(cardPerson, () => {}, REQUEST),
    parent,
    window.document as unknown as Document,
  );
  expect(within(parent).getAllByText(cardPerson.what).length).toBeGreaterThan(0);
});
