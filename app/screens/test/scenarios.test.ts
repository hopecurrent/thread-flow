// SPDX-License-Identifier: LicenseRef-Proprietary
// The views the core itself gave, drawn: every screen in the core's scenario
// baselines (crates/service/tests/scenarios/baselines/) and in the program's kept
// tapes (crates/program/tests/tapes/), each checked against the generated
// types as it loads, then drawn, and kept as one HTML file for each scenario
// or tape in test/rendered/scenarios/. One baseline then runs from an event
// to the page: a change in what the core decides or in what a screen draws is
// a diff here.
import { readdirSync, readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { rendered } from "./draw.ts";
import { checkScreen } from "./views.ts";

const ROOT = new URL("../../../", import.meta.url);
const SCREENS = new Set(["list", "card", "new", "help", "status"]);

type Turn = { readonly views: readonly { readonly kind: string }[] };

/** An insta snapshot's value: the JSON after its header. */
function snapshot(text: string): Turn[] {
  return JSON.parse(text.split(/^---$/m).slice(2).join("---")) as Turn[];
}

/** A tape's turns: every line after the first. */
function tape(text: string): Turn[] {
  return text
    .trim()
    .split("\n")
    .slice(1)
    .map((line) => JSON.parse(line) as Turn);
}

const baselines = new URL("crates/service/tests/scenarios/baselines/", ROOT);
const tapes = new URL("crates/program/tests/tapes/", ROOT);

const sources: [string, Turn[]][] = [
  ...readdirSync(baselines)
    .filter((file) => file.endsWith(".snap"))
    .sort()
    .map((file): [string, Turn[]] => [
      `core-${file.slice(0, -".snap".length)}`,
      snapshot(readFileSync(new URL(file, baselines), "utf8")),
    ]),
  ...readdirSync(tapes, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()
    .map((name): [string, Turn[]] => [
      `tape-${name}`,
      tape(readFileSync(new URL(`${name}/tape.jsonl`, tapes), "utf8")),
    ]),
];

/** Every screen among the turns' views, drawn, each under its turn. */
function drawn(turns: Turn[]): string {
  return turns
    .flatMap((turn, at) =>
      turn.views
        .filter((view) => SCREENS.has(view.kind))
        .map((view) => `<!-- turn ${at}: ${view.kind} -->\n${rendered(checkScreen(view))}`),
    )
    .join("\n");
}

test("the core's scenarios and the kept tapes are there to draw", () => {
  expect(sources.length).toBeGreaterThan(0);
});

test.each(sources)("%s draws as kept", async (name, turns) => {
  await expect(drawn(turns)).toMatchFileSnapshot(`./rendered/scenarios/${name}.html`);
});
