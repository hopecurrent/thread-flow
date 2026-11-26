// SPDX-License-Identifier: LicenseRef-Proprietary
import { expect, test } from "vitest";
import fc from "fast-check";
import { h } from "../src/h.ts";

// The node's own rule, over any children at all: a false or missing child is
// left out, and the rest keep their order.
test("a node keeps only the children that are there, in order", () => {
  fc.assert(
    fc.property(
      fc.array(fc.oneof(fc.string(), fc.constant(false), fc.constant(null))),
      (children) => {
        const kept = h("div", {}, children).children;
        expect(kept).toEqual(children.filter((child) => typeof child === "string"));
      },
    ),
  );
});
