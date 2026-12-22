#!/usr/bin/env node
// SPDX-License-Identifier: LicenseRef-Proprietary
//
// Runs the one gate against the known good and the three known-bad pages, side
// by side, and asserts that each break trips a different check.
//
//   node gate/known-bad.mjs
//
// Exit 0 when the known good passes and each break fails on its own check;
// exit 1 otherwise. A break that trips an extra check is printed as a warning,
// because a break the checks cannot keep apart is worth saying out loud.

import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const gateDir = dirname(fileURLToPath(import.meta.url));
const root = join(gateDir, "..");
const gate = join(gateDir, "check.mjs");
const brief = join(root, "brief.md");

const CHECK_HEADING = 'the page answers and the heading says "Notes"';
const CHECK_FORM = "the form posts and the answer is kept in answers.txt";
const CHECK_CONSOLE = "the console reports no error";

const cases = [
  { label: "known good", tree: root, expectPass: true },
  { label: "the heading drifts from the brief", tree: join(root, "known-bad", "heading-drift"), expectPass: false, check: CHECK_HEADING },
  { label: "the answer is not kept where the brief said", tree: join(root, "known-bad", "answer-not-kept"), expectPass: false, check: CHECK_FORM },
  { label: "a script throws", tree: join(root, "known-bad", "script-throws"), expectPass: false, check: CHECK_CONSOLE },
];

function run(tree) {
  const r = spawnSync(process.execPath, [gate, "--tree", tree, "--brief", brief], { encoding: "utf8" });
  const out = `${r.stdout ?? ""}${r.stderr ?? ""}`;
  const failed = [...out.matchAll(/^FAIL {2}(.+)$/gm)].map((m) => m[1].trim());
  return { code: r.status, out, failed };
}

let ok = true;
const caught = new Map();

console.log("gate, aimed at each tree:\n");
for (const c of cases) {
  const r = run(c.tree);
  const rel = c.tree === root ? "site/" : `known-bad/${c.tree.split(/[\\/]/).pop()}/`;
  console.log(`  ${r.code === 0 ? "PASS" : "FAIL"} (exit ${r.code})  ${rel.padEnd(24)} — ${c.label}`);

  if (c.expectPass) {
    if (r.code !== 0 || r.failed.length) { ok = false; console.log("      expected the known good to pass, but it did not"); }
    continue;
  }
  if (r.code === 0) { ok = false; console.log("      expected a fail, but the gate passed"); }
  if (!r.failed.includes(c.check)) { ok = false; console.log(`      expected "${c.check}" to fail, but it did not`); }
  const extras = r.failed.filter((f) => f !== c.check);
  if (extras.length) console.log(`      warning: this break also tripped: ${extras.join("; ")}`);
  if (caught.has(c.check)) { ok = false; console.log(`      "${c.check}" already caught another break`); }
  caught.set(c.check, c.label);
}

console.log("\nwhich check each break caught:");
for (const [check, label] of caught) console.log(`  ${check}\n      <- ${label}`);
console.log(`\n${new Set(caught.keys()).size} distinct check(s) caught the ${cases.length - 1} breaks.`);
console.log(ok ? "known-bad: PASS — the good passes and each break fails on its own check" : "known-bad: FAIL");
process.exit(ok ? 0 : 1);
