// SPDX-License-Identifier: LicenseRef-Proprietary
// Every recorded view and every view kept from the app's dumps, drawn into a
// DOM, with its HTML kept as a file in test/rendered/: a change to what a
// screen draws shows as a diff a person reviews, and stands only once the
// file is written again (`vitest -u`).
import { expect, test } from "vitest";
import { rendered } from "./draw.ts";
import { ALL, KEPT } from "./views.ts";

test.each(Object.entries({ ...ALL, ...KEPT }))("%s draws as kept", async (name, view) => {
  await expect(rendered(view)).toMatchFileSnapshot(`./rendered/${name}.html`);
});
