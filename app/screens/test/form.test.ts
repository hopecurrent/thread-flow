// SPDX-License-Identifier: LicenseRef-Proprietary
import assert from "node:assert/strict";
import { test } from "vitest";
import { isBlank, named, type Field } from "../src/form.ts";

const field = (name: string, value = ""): Field => ({
  name,
  value,
  checked: false,
  disabled: false,
  focus() {},
});

test("named finds every control with a name, in order", () => {
  const a = field("waits_on", "1");
  const b = field("what");
  const c = field("waits_on", "2");
  assert.deepEqual(named({ elements: [a, b, c] }, "waits_on"), [a, c]);
});

test("named finds nothing for a name no control has", () => {
  assert.deepEqual(named({ elements: [field("what")] }, "doer"), []);
});

test("a field with nothing or only spaces in it is blank", () => {
  assert.ok(isBlank(field("what", "")));
  assert.ok(isBlank(field("what", " \n\t ")));
});

test("a field with a word in it is not blank", () => {
  assert.ok(!isBlank(field("what", " a ")));
});
