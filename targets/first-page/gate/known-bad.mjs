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
const CHECK_UNCHANGED = "the page is unchanged when nothing changed";

// Every check the gate can report, and what covers it. A check no break trips
// must be named here with the reason it cannot be tripped, so that an uncovered
// check is a red runner and not a quiet gap: a check that cannot fail is not a
// check, and a gap nobody has written down is a check nobody has questioned.
const COVERAGE = [
  { check: CHECK_HEADING, covered: "known-bad/heading-drift" },
  { check: CHECK_FORM, covered: "known-bad/answer-not-kept" },
  { check: CHECK_CONSOLE, covered: "known-bad/script-throws" },
  {
    check: CHECK_UNCHANGED,
    untrippable:
      "the gate starts its own server, which serves the tree's files and reads one per\n" +
      "                 request, so two fetches back to back give the file's bytes and nothing\n" +
      "                 writes the page between them. What this check is for — a host that\n" +
      "                 injects something varying per request, a nonce or a stamp — is exactly\n" +
      "                 what the gate's own server cannot do, because the gate is the server.\n" +
      "                 It has teeth only against the host that serves the page for real.",
  },
];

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

console.log("\ncoverage — every check the gate reports:");
let uncovered = 0;
for (const row of COVERAGE) {
  const by = caught.get(row.check);
  if (by) {
    console.log(`  covered      ${row.check}\n               <- ${by}`);
  } else if (row.untrippable) {
    console.log(`  untrippable  ${row.check}\n               ${row.untrippable}`);
  } else {
    uncovered += 1;
    ok = false;
    console.log(`  UNCOVERED    ${row.check}\n               no break trips it, and no reason is written down`);
  }
}
if (uncovered) console.log(`\n${uncovered} check(s) uncovered with no reason given: say why, or add a break that trips it.`);

console.log(ok ? "\nknown-bad: PASS — the good passes, each break fails on its own check, and every check is accounted for" : "\nknown-bad: FAIL");
process.exit(ok ? 0 : 1);
